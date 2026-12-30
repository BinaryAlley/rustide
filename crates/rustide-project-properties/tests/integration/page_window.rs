//! Integration tests for the page as it is drawn: what the mouse and the keys do in it.

use gpui::{
    Context, Entity, IntoElement, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, ParentElement as _, Render, Styled as _, VisualTestContext, Window,
    div, px, size,
};
use rustide_user_interface::DocumentWell;
use serde_json::Value;

use crate::properties_shell::{GATE, PropertiesShell};

/// A window that shows the document in front.
struct DocumentRoom {
    /// The documents.
    documents: Entity<DocumentWell>,
    /// Whether the document is in another window now.
    is_empty: bool,
}

impl Render for DocumentRoom {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().children(self.documents.read(context).active().filter(|_| !self.is_empty).map(|entry| entry.view().clone()))
    }
}

/// Opens a window with the document in front of `shell`.
fn open_window(shell: &PropertiesShell) -> VisualTestContext {
    let documents = shell.documents.clone();
    let mut context = shell.context.clone();
    let (_, opened) = context.add_window_view(move |_, room_context| {
        room_context.observe(&documents, |_, _, observer_context| observer_context.notify()).detach();
        DocumentRoom { documents, is_empty: false }
    });
    opened.simulate_resize(size(px(1_400.0), px(2_000.0)));
    let mut window = opened.clone();
    window.update(|activated, _| activated.activate_window());
    draw(&mut window);
    window
}

/// Takes the document out of `window`, or brings it back into it, as floating and docking do.
fn show_document(window: &mut VisualTestContext, is_shown: bool) {
    window.update(|shown, app| {
        if is_shown {
            shown.activate_window();
        }
        if let Some(Some(room)) = shown.root::<DocumentRoom>() {
            room.update(app, |changed, context| {
                changed.is_empty = !is_shown;
                context.notify();
            });
        }
    });
    draw(window);
}

/// Draws the window twice, after everything that was started has ended: what is drawn first notes where it is.
fn draw(window: &mut VisualTestContext) {
    for _ in 0..2 {
        window.run_until_parked();
        window.update(|drawn, app| {
            drawn.refresh();
            drawn.draw(app).clear(app);
        });
    }
    window.run_until_parked();
}

/// Clicks on what tests call `name` with `button`.
///
/// # Panics
///
/// Panics when that is not drawn, which makes the test fail.
#[expect(clippy::expect_used, reason = "a click on nothing must fail the test")]
fn click(window: &mut VisualTestContext, name: &'static str, button: MouseButton) {
    let position = window.debug_bounds(name).expect("what is clicked is drawn").center();
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.simulate_event(MouseDownEvent { position, modifiers: Modifiers::none(), button, click_count: 1, first_mouse: false });
    window.simulate_event(MouseUpEvent { position, modifiers: Modifiers::none(), button, click_count: 1 });
    draw(window);
}

/// Covers PROJPROP-002, PROJPROP-003 and PROJPROP-005.
#[test]
fn render_when_a_page_opens_should_have_the_search_above_the_navigation_and_the_settings() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");

    // Act
    let mut window = open_window(&shell);

    // Assert
    let mut bounds = |name: &'static str| window.debug_bounds(name).expect("the part is drawn");
    let (search, navigation, settings) = (bounds("project-properties-search"), bounds("project-properties-navigation"), bounds("project-properties-settings"));
    assert!(search.bottom() <= navigation.top() && navigation.right() <= settings.left());
    assert!(bounds("project-properties-heading-Application").top() < bounds("project-properties-heading-Build").top());
    let (end, last) = (bounds("project-properties-end"), bounds("project-property-run-post-build-event"));
    assert!(end.top() >= last.bottom() && end.size.height > last.size.height, "the last section can be scrolled to the top");
}

/// Covers PROJPROP-004: a click in the navigation scrolls to the section, and its category opens.
#[test]
fn simulate_click_when_a_category_is_clicked_should_scroll_to_it_and_open_it() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let mut window = open_window(&shell);
    let was_open = window.debug_bounds("project-properties-section-Events").is_some();

    // Act
    click(&mut window, "project-properties-category-Build", MouseButton::Left);

    // Assert
    let heading = window.debug_bounds("project-properties-heading-Build").expect("the heading is drawn");
    let settings = window.debug_bounds("project-properties-settings").expect("the settings are drawn");
    assert!(!was_open && window.debug_bounds("project-properties-section-Events").is_some());
    assert!((heading.top() - settings.top()).abs() < heading.size.height, "{heading:?} {settings:?}");
}

/// Covers PROJPROP-030: a text counts with Enter or when the box is left, and Esc brings the value before back.
#[test]
fn simulate_input_when_a_text_is_typed_should_count_only_once_it_is_accepted() {
    // Arrange
    let shell = PropertiesShell::with_page(&GATE.replace("Exe", "Library")).expect("the page opens");
    let before = shell.gate();
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "project-property-box-assembly-name", MouseButton::Left);
    window.simulate_input("Gate");
    draw(&mut window);
    let typed = (shell.property("assembly-name", "/values/0/typed"), shell.gate());
    window.simulate_keystrokes("escape");
    draw(&mut window);
    let forgotten = shell.property("assembly-name", "/values/0/typed");
    window.simulate_input("Gate");
    window.simulate_keystrokes("enter");
    shell.wait_until(|waiting| waiting.gate().contains("<AssemblyName>Gate</AssemblyName>"));
    draw(&mut window);
    click(&mut window, "project-property-box-default-namespace", MouseButton::Left);
    window.simulate_input("River");
    window.simulate_keystrokes("tab");
    shell.wait_until(|waiting| waiting.gate().contains("<RootNamespace>River</RootNamespace>"));

    // Assert
    assert_eq!(typed, ("Gate".into(), before));
    assert_eq!(forgotten, Value::Null);
}

/// Covers PROJPROP-030 with DOCWELL-067: what is typed counts when the page goes to another window, when its box is left there, and when it is left back in the
/// first window.
#[test]
fn simulate_input_when_the_page_changes_its_window_should_count_once_the_box_is_left() {
    // Arrange
    let usings = "  <ItemGroup>\r\n    <Using Include=\"Reed\" />\r\n    <Using Include=\"Mill\" />\r\n  </ItemGroup>\r\n\r\n</Project>";
    let shell = PropertiesShell::with_page(&GATE.replace("</Project>", usings)).expect("the page opens");
    let mut well = open_window(&shell);

    // Act
    click(&mut well, "project-property-box-default-namespace", MouseButton::Left);
    well.simulate_input("River");
    show_document(&mut well, false);
    let mut floating = open_window(&shell);
    shell.wait_until(|waiting| waiting.gate().contains("<RootNamespace>River</RootNamespace>"));
    shell.wait_until_written();
    draw(&mut floating);
    for (name, typed, written) in [
        ("project-property-box-assembly-name", "Gate", "<AssemblyName>Gate</AssemblyName>"),
        ("project-using-alias-0", "Water", "<Using Include=\"Reed\" Alias=\"Water\" />"),
    ] {
        click(&mut floating, name, MouseButton::Left);
        floating.simulate_input(typed);
        floating.simulate_keystrokes("tab");
        shell.wait_until(|waiting| waiting.gate().contains(written));
        shell.wait_until_written();
        draw(&mut floating);
    }
    show_document(&mut floating, false);
    show_document(&mut well, true);
    click(&mut well, "project-using-alias-1", MouseButton::Left);
    well.simulate_input("Wheel");
    well.simulate_keystrokes("tab");
    shell.wait_until(|waiting| waiting.gate().contains("<Using Include=\"Mill\" Alias=\"Wheel\" />"));

    // Assert
    let gate = shell.gate();
    let kept = ["<RootNamespace>River</RootNamespace>", "<AssemblyName>Gate</AssemblyName>", "<Using Include=\"Reed\" Alias=\"Water\" />"];
    assert!(kept.iter().all(|written| gate.contains(written)), "{gate}");
}

/// Covers PROJPROP-030 and PROJPROP-032: a check box counts at once.
#[test]
fn simulate_click_when_a_check_box_is_clicked_should_write_it() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "project-property-check-implicit-usings", MouseButton::Left);
    shell.wait_until(|waiting| waiting.gate().contains("<ImplicitUsings>"));

    // Assert
    assert!(shell.gate().contains("<ImplicitUsings>enable</ImplicitUsings>"));
}

/// Covers PROJPROP-023 and PROJPROP-024: both the gear and a right click open the menu, whose rows run commands.
#[test]
fn simulate_click_when_the_gear_is_clicked_should_open_the_menu_of_the_row() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "project-property-gear-output-type", MouseButton::Left);
    let by_gear = window.debug_bounds("menu-0").is_some();
    window.simulate_keystrokes("escape");
    draw(&mut window);
    let closed = window.debug_bounds("menu-0").is_none();
    click(&mut window, "project-property-output-type", MouseButton::Right);

    // Assert
    assert!(by_gear && closed && window.debug_bounds("menu-0").is_some(), "{by_gear} {closed}");
}

/// Covers PROJPROP-010 and PROJPROP-011: typing in the search box searches at once, and Esc ends it.
#[test]
fn simulate_input_when_the_search_box_is_used_should_search_at_once() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let mut window = open_window(&shell);
    let all = shell.properties().len();

    // Act
    click(&mut window, "project-properties-search", MouseButton::Left);
    window.simulate_input("nullable");
    draw(&mut window);
    let found = shell.properties();
    window.simulate_keystrokes("escape");
    draw(&mut window);

    // Assert
    assert_eq!((found, shell.properties().len()), (vec!["nullable".to_owned()], all));
}

/// Covers PROJPROP-043: a using is typed and added, its box changes it, and its button deletes it.
#[test]
fn simulate_click_when_the_table_of_usings_is_used_should_write_each_change() {
    // Arrange
    let shell = PropertiesShell::with_page(GATE).expect("the page opens");
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "project-using-new-name", MouseButton::Left);
    window.simulate_input("River");
    draw(&mut window);
    let typed = (shell.page("/globalUsings/new/using"), shell.gate());
    click(&mut window, "project-using-add", MouseButton::Left);
    shell.wait_until(|waiting| waiting.gate().contains("<Using Include=\"River\" />"));
    shell.wait_until_written();
    draw(&mut window);
    let emptied = shell.page("/globalUsings/new/using");
    click(&mut window, "project-using-alias-0", MouseButton::Left);
    window.simulate_input("Water");
    window.simulate_keystrokes("tab");
    shell.wait_until(|waiting| waiting.gate().contains("<Using Include=\"River\" Alias=\"Water\" />"));
    shell.wait_until_written();
    draw(&mut window);
    click(&mut window, "project-using-delete-0", MouseButton::Left);
    shell.wait_until(|waiting| !waiting.gate().contains("<Using "));

    // Assert
    assert_eq!(typed, ("River".into(), GATE.to_owned()));
    assert_eq!((emptied, shell.gate()), (Value::Null, GATE.to_owned()));
}

/// Covers PROJPROP-043: Space changes the check box that has the focus, and the heading stands above the lines.
#[test]
fn simulate_keystrokes_when_a_check_box_of_the_table_has_the_focus_should_change_it() {
    // Arrange
    let text = GATE.replace("\r\n</Project>", "\r\n  <ItemGroup>\r\n    <Using Include=\"System.Math\" />\r\n  </ItemGroup>\r\n</Project>");
    let shell = PropertiesShell::with_page(&text).expect("the page opens");
    let mut window = open_window(&shell);

    // Act
    let (heading, line) = (window.debug_bounds("project-using-heading"), window.debug_bounds("project-using-0"));
    click(&mut window, "project-using-alias-0", MouseButton::Left);
    window.simulate_keystrokes("tab");
    window.simulate_keystrokes("space");
    shell.wait_until(|waiting| waiting.gate().contains("Static=\"true\""));

    // Assert
    assert!(heading.zip(line).is_some_and(|(above, below)| above.bottom() <= below.top()), "{heading:?} {line:?}");
}
