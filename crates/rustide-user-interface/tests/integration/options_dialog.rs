//! Integration tests for the options window on the screen (specs/options/options-window.md): its place and size, the mouse, the keyboard, and the other
//! windows, which wait for it. What the window holds is in `options_window.rs`.

use gpui::{
    App, Bounds, Hsla, KeyDownEvent, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Quad, ScaledPixels, ScrollDelta, ScrollEvent,
    VisualTestContext, point, px, size,
};
use rustide_commands::CommandOutcome;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, ExitProgress, FLOAT, RegistrationError, SettingsRegistry, exit_progress, register_options_entry, to_color};
use serde_json::{Value, json};

use crate::{
    file_command_shell::EXPLORER,
    options_shell::{
        DEPTH, IS_DEEP, IS_LARGE, IS_LATE, IS_LOUD, IS_ON, IS_PRECISE, IS_TRACKING, LEVEL, OptionsShell, PLANNED_CHOICE_LABEL, PLANNED_LABEL,
        PLANNED_NUMBER_LABEL, REACH, TONE, TestLevel, bounds_of, click, drawn, entry_of, press,
    },
};

/// The size the window opens with, its title bar included.
const FIRST_SIZE: (f32, f32) = (900.0, 600.0);

/// The smallest size the window can have.
const SMALLEST_SIZE: (f32, f32) = (640.0, 420.0);

/// Room for rounding when two lengths are compared.
const TOLERANCE: f32 = 1.0;

/// The parts of the window besides the page, by their debug selectors.
const PARTS: [&str; 5] = ["options-search-box", "options-tree", "options-page", "dialog-button-OK", "dialog-button-Cancel"];

/// Something that the user does in a window.
type WindowAction = fn(&mut VisualTestContext);

/// A way in which the user asks to close Rustide, given its main window.
type WishToClose = fn(&OptionsShell, &mut VisualTestContext);

/// Returns the width and height of `window`.
fn size_of(window: &mut VisualTestContext) -> (f32, f32) {
    let bounds = window.update(|drawn_window, _| drawn_window.bounds());
    (f32::from(bounds.size.width), f32::from(bounds.size.height))
}

/// Makes `window` `width` wide and `height` high, as dragging its edges does.
fn resize(window: &mut VisualTestContext, (width, height): (f32, f32)) {
    window.simulate_resize(size(px(width), px(height)));
    window.run_until_parked();
}

/// Returns the index of the entry `id` among the rows of the tree that can be seen.
fn row_of(shell: &OptionsShell, id: &str) -> Option<usize> {
    let tree = shell.window_field("tree");
    let mut hidden_below: Option<u64> = None;
    let mut index = 0_usize;
    for entry in tree.as_array()? {
        let depth = entry.get("depth").and_then(Value::as_u64)?;
        if hidden_below.is_some_and(|limit| depth > limit) {
            continue;
        }
        hidden_below = (entry.get("isExpanded") == Some(&json!(false))).then_some(depth);
        if entry.get("id") == Some(&json!(id)) {
            return Some(index);
        }
        index += 1;
    }
    None
}

/// Returns where the row of the entry `id` is drawn.
fn row(shell: &OptionsShell, window: &mut VisualTestContext, id: &str) -> Bounds<Pixels> {
    let index = row_of(shell, id).unwrap_or(usize::MAX);
    drawn(window, &format!("tree-row-{index}"))
}

/// Double-clicks the name in the row of the entry `id`.
fn double_click(shell: &OptionsShell, window: &mut VisualTestContext, id: &str) {
    let position = row(shell, window, id).center();
    for click_count in [1, 2] {
        let modifiers = Modifiers::none();
        window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
        window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
    }
    window.run_until_parked();
}

/// Returns the selector of the whole control of `name`, its box and its label.
fn control(name: &str) -> String {
    format!("options-setting-{name}")
}

/// Returns the selector of the box of the number or the list of `name`, without its label.
fn box_of(name: &str) -> String {
    format!("options-box-{name}")
}

/// Returns the color of the border of the box with the debug selector `selector`, if a box of that size is painted there. gpui paints a border as four
/// strips: quads of the whole box in the border's color, each cut to one edge by its content mask.
fn border_of(window: &mut VisualTestContext, selector: &str) -> Option<Hsla> {
    let (quads, scale_factor) = window.update(|drawn_window, _| (drawn_window.painted_quads(), drawn_window.scale_factor()));
    let bounds = drawn(window, selector).scale(scale_factor);
    let is_the_box = |quad: &Bounds<ScaledPixels>| {
        (quad.size.width.0 - bounds.size.width.0).abs() < 1.5 && (quad.size.height.0 - bounds.size.height.0).abs() < 1.5 && quad.contains(&bounds.center())
    };
    let is_strip = |quad: &Quad| quad.content_mask.bounds.size.height.0 * 2.0 < quad.bounds.size.height.0;
    quads.iter().find(|quad| is_the_box(&quad.bounds) && is_strip(quad)).and_then(|quad| quad.background.as_solid())
}

/// Covers OPTIONS-005, OPTIONS-010, OPTIONS-011 and OPTIONS-012.
#[test]
fn open_when_there_is_a_main_window_should_open_one_window_centered_over_it() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");

    // Act
    let (mut main_window, mut window) = shell.open_windows("alpha.general");

    // Assert
    assert_eq!(window.window_title().as_deref(), Some("Options"));
    assert_eq!(size_of(&mut window), FIRST_SIZE);
    let centers = [&mut main_window, &mut window].map(|each| each.update(|drawn_window, _| drawn_window.bounds().center()));
    assert_eq!(centers.first(), centers.last());
    let [search, tree, page, accept, cancel] = PARTS.map(|part| drawn(&mut window, part));
    assert!(search.bottom() <= tree.top() && (search.size.width - tree.size.width).abs() <= px(TOLERANCE), "{search:?}, {tree:?}");
    assert!(tree.right() < page.left() && tree.bottom() <= accept.top() && page.bottom() <= accept.top(), "{tree:?}, {page:?}, {accept:?}");
    assert!(accept.right() < cancel.left() && accept.top() == cancel.top(), "{accept:?}, {cancel:?}");
    assert!((tree.size.width - px(242.0)).abs() <= px(TOLERANCE), "the measured width: {tree:?}");
    assert!((row(&shell, &mut window, "alpha").size.height - px(18.0)).abs() <= px(TOLERANCE), "OPTIONS-020");
}

/// Covers OPTIONS-004: there is never a second window, and the one that is open comes to the front.
#[test]
fn open_when_the_window_is_open_should_bring_it_to_the_front_and_open_no_other() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (mut main_window, mut window) = shell.open_windows("alpha.general");
    let windows = shell.shell.context.windows();
    main_window.update(|drawn_window, _| drawn_window.activate_window());

    // Act
    shell.open_at("beta.last");
    shell.shell.context.run_until_parked();

    // Assert
    assert_eq!(shell.shell.context.windows(), windows);
    assert!(window.update(|drawn_window, _| drawn_window.is_window_active()));
    assert_eq!(shell.window_field("page"), json!("beta.last"));
}

/// Covers OPTIONS-011, OPTIONS-012, OPTIONS-013 and OPTIONS-015, down to the smallest size.
#[test]
fn simulate_resize_when_the_window_changes_should_grow_the_page_and_keep_the_rest_in_place() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let [search_before, tree_before, page_before, _, cancel_before] = PARTS.map(|part| drawn(&mut window, part));

    for new_size in [SMALLEST_SIZE, (1_200.0, 800.0)] {
        // Act
        resize(&mut window, new_size);

        // Assert
        let [search, tree, page, accept, cancel] = PARTS.map(|part| drawn(&mut window, part));
        let (wider, higher) = (px(new_size.0 - FIRST_SIZE.0), px(new_size.1 - FIRST_SIZE.1));
        let is = |length: Pixels, expected: Pixels| (length - expected).abs() <= px(TOLERANCE);
        assert!(search == search_before && tree.origin == tree_before.origin, "{new_size:?}");
        assert!(is(tree.size.width, tree_before.size.width) && is(tree.size.height, tree_before.size.height + higher), "{new_size:?}: {tree:?}");
        assert!(is(page.size.width, page_before.size.width + wider) && is(page.size.height, page_before.size.height + higher), "{new_size:?}: {page:?}");
        assert!(is(cancel.right(), cancel_before.right() + wider) && is(cancel.bottom(), cancel_before.bottom() + higher), "{new_size:?}: {cancel:?}");
        assert!(accept.right() < cancel.left() && cancel.right() <= px(new_size.0) && cancel.bottom() <= px(new_size.1), "{new_size:?}");
    }
}

/// Covers OPTIONS-014 for stage 1: the size is kept until Rustide exits, the place is not.
#[test]
fn open_when_the_window_had_another_size_before_should_have_it_again_and_be_centered() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (mut main_window, mut window) = shell.open_windows("alpha.general");
    resize(&mut window, (1_000.0, 700.0));
    shell.run("options.cancel", &[]);

    // Act
    let mut again = shell.open_window("alpha.general");

    // Assert
    assert_eq!(size_of(&mut again), (1_000.0, 700.0));
    let centers = [&mut main_window, &mut again].map(|each| each.update(|drawn_window, _| drawn_window.bounds().center()));
    assert_eq!(centers.first(), centers.last());
}

/// Covers OPTIONS-011, OPTIONS-050 and OPTIONS-051: each way to close the window, with the mouse and the keys.
#[test]
fn close_when_the_user_closes_the_window_should_keep_the_changes_only_with_ok() {
    let ways: [(&str, WindowAction, bool); 5] = [
        ("OK", |window| click(window, "dialog-button-OK"), true),
        ("Enter", |window| press(window, "enter"), true),
        ("Cancel", |window| click(window, "dialog-button-Cancel"), false),
        ("Esc", |window| press(window, "escape"), false),
        ("the close button", |window| click(window, "dialog-close"), false),
    ];
    for (name, close, is_kept) in ways {
        // Arrange
        let mut shell = OptionsShell::new().expect("the shell can be set up");
        let (_main_window, mut window) = shell.open_windows("alpha.general");
        shell.choose(&IS_ON, true);

        // Act
        close(&mut window);
        shell.shell.context.run_until_parked();

        // Assert
        assert_eq!(shell.shell.context.windows().len(), 1, "{name}");
        assert_eq!((shell.window_state(), shell.in_force(&IS_ON)), (Value::Null, is_kept), "{name}");
    }
}

/// Covers OPTIONS-051 for the close request of the operating system.
#[test]
fn simulate_close_when_the_window_is_open_should_drop_the_changes() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    shell.choose(&IS_ON, true);

    // Act
    window.simulate_close();
    shell.shell.context.run_until_parked();

    // Assert
    assert_eq!(shell.shell.context.windows().len(), 1);
    assert_eq!((shell.window_state(), shell.in_force(&IS_ON)), (Value::Null, false));
}

/// Covers OPTIONS-006: a wish to close Rustide that can wait closes nothing while the window is open, and shows the user what it waits for. Afterwards it
/// works.
#[test]
fn simulate_close_when_the_main_window_shall_close_should_bring_the_open_window_to_the_front() {
    let wishes: [(&str, WishToClose); 2] = [
        ("the close row of the taskbar button", |_, main_window| {
            main_window.simulate_close();
        }),
        ("File > Exit", |shell, _| {
            shell.run("file.exit", &[]);
        }),
    ];
    for (wish, ask_to_close) in wishes {
        // Arrange
        let mut shell = OptionsShell::new().expect("the shell can be set up");
        let (mut main_window, mut window) = shell.open_windows("alpha.general");
        shell.choose(&IS_ON, true);
        main_window.update(|opened, _| opened.activate_window());
        main_window.run_until_parked();
        let is_behind = !window.update(|opened, _| opened.is_window_active());
        let before = shell.window_state();

        // Act
        ask_to_close(&shell, &mut main_window);
        shell.shell.context.run_until_parked();

        // Assert
        assert_eq!((shell.shell.context.windows().len(), shell.window_state()), (2, before), "{wish}");
        assert_eq!(shell.shell.context.read(exit_progress), ExitProgress::Running, "{wish}");
        assert!(is_behind && window.update(|opened, _| opened.is_window_active()), "{wish}: the window is in front");
        press(&mut window, "escape");
        ask_to_close(&shell, &mut main_window);
        shell.settle();
        assert_eq!(shell.shell.context.read(exit_progress), ExitProgress::Ended, "{wish}: once the window is closed Rustide exits");
    }
}

/// Covers OPTIONS-041: a click on the box or on the label switches it, and what is disabled or planned stays as it is.
#[test]
fn simulate_click_when_a_check_box_or_its_label_is_clicked_should_switch_it() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let whole = drawn(&mut window, &control(IS_ON.name));
    let box_bounds = drawn(&mut window, &format!("options-check-box-{}", IS_ON.name));
    let on_the_label = point(box_bounds.right() + px(12.0), box_bounds.center().y);

    // Act
    click(&mut window, &control(IS_LOUD.name));
    let disabled = shell.shown(&IS_LOUD);
    click(&mut window, &format!("options-check-box-{}", IS_ON.name));
    let after_the_box = shell.shown(&IS_ON);
    click(&mut window, &control(IS_LOUD.name));
    let enabled = shell.shown(&IS_LOUD);
    window.simulate_click(on_the_label, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(whole.contains(&box_bounds.center()) && whole.contains(&on_the_label), "the label stands right of the box: {whole:?}, {box_bounds:?}");
    assert!((box_bounds.size.width - px(13.0)).abs() <= px(TOLERANCE) && box_bounds.size.width == box_bounds.size.height, "{box_bounds:?}");
    assert_eq!((disabled, enabled), ((Some(true), Some(false)), (Some(false), Some(true))));
    assert_eq!((after_the_box, shell.shown(&IS_ON)), ((Some(true), Some(true)), (Some(false), Some(false))));
    assert!(!shell.in_force(&IS_ON), "OPTIONS-052");
}

/// Covers OPTIONS-041, THEMEDARK-206 and AGENTS.md rule 58: the page draws the check box that all dialogs share, with its mark only while the setting is on,
/// and in the colors that say whether it can be used.
#[test]
fn open_when_a_page_has_check_boxes_should_draw_the_shared_one_in_the_color_of_its_state() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let colors = Theme::dark().colors;
    let box_of = |name: &str| format!("options-check-box-{name}");
    let look = |shown: &mut VisualTestContext, name: &str| {
        let (quads, scale_factor) = shown.update(|drawn_window, _| (drawn_window.painted_quads(), drawn_window.scale_factor()));
        let bounds = drawn(shown, &box_of(name)).scale(scale_factor);
        let is_the_box = |width: f32| (width - bounds.size.width.0).abs() < 1.5;
        let outline = quads.iter().find(|quad| quad.bounds.contains(&bounds.center()) && is_the_box(quad.bounds.size.width.0)).map(|quad| quad.border_color);
        (outline, bounds_of(shown, &format!("{}-check", box_of(name))).is_some())
    };
    let before = [IS_ON.name, IS_LOUD.name, PLANNED_LABEL].map(|name| look(&mut window, name));

    // Act
    click(&mut window, &control(IS_ON.name));
    let after = [IS_ON.name, IS_LOUD.name].map(|name| look(&mut window, name));

    // Assert
    let [usable, disabled, planned] = [colors.dialog_check_box_outline, colors.text_disabled, colors.not_implemented_text].map(|color| Some(to_color(color)));
    assert_eq!(before, [(usable, false), (disabled, true), (planned, false)], "{before:?}");
    assert_eq!(after, [(usable, true), (usable, true)], "the second one depends on the first");
}

/// Covers OPTIONS-015, OPTIONS-040 and OPTIONS-041: where the parts of a page stand, also at the smallest size, where long texts wrap.
#[test]
fn open_when_a_page_is_drawn_should_place_its_parts_below_each_other_inside_the_page() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let description = format!("options-description-{}", IS_ON.name);
    let height_at_first = drawn(&mut window, &description).size.height;

    // Act
    resize(&mut window, SMALLEST_SIZE);

    // Assert
    let page = drawn(&mut window, "options-page");
    let described = drawn(&mut window, &description);
    let [on, loud, large, tracking] = [&IS_ON, &IS_LOUD, &IS_LARGE, &IS_TRACKING].map(|setting| drawn(&mut window, &control(setting.name)));
    let boxes = [&IS_ON, &IS_LOUD].map(|setting| drawn(&mut window, &format!("options-check-box-{}", setting.name)));
    let [on_box, loud_box] = boxes;
    assert!(on.bottom() <= described.top() && described.bottom() <= loud.top(), "{on:?}, {described:?}, {loud:?}");
    assert!(loud.bottom() <= large.top() && large.bottom() <= tracking.top(), "{loud:?}, {large:?}, {tracking:?}");
    assert!((loud_box.left() - on_box.left() - px(20.0)).abs() <= px(TOLERANCE), "a dependent setting is indented: {on_box:?}, {loud_box:?}");
    assert!((described.left() - on_box.right()).abs() < px(20.0) && described.left() > on_box.right(), "the description starts in line with the label");
    assert!(described.left() >= page.left() && described.right() <= page.right(), "{described:?} in {page:?}");
    assert!(described.size.height > height_at_first, "the text has more lines: {described:?}, before {height_at_first:?}");
}

/// Covers OPTIONS-015: the scroll bar is there only when it is needed, the rest of the window stays, and the last line can be reached.
#[test]
fn simulate_event_when_a_page_is_too_tall_should_scroll_it_and_leave_the_rest() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.restarting");
    let scroll_bar_of_the_short_page = bounds_of(&mut window, "options-page-scroll-bar");
    shell.open_at("beta.deep.long");
    window.run_until_parked();
    let parts_before = PARTS.map(|part| drawn(&mut window, part));
    let page = drawn(&mut window, "options-page");
    let is_visible = |visible_window: &mut VisualTestContext| {
        bounds_of(visible_window, &control(IS_DEEP.name)).is_some_and(|setting| setting.top() >= page.top() && setting.bottom() <= page.bottom())
    };
    let was_visible = is_visible(&mut window);

    // Act
    window.simulate_event(ScrollEvent { position: page.center(), delta: ScrollDelta::Pixels(point(px(0.0), px(-100_000.0))), ..ScrollEvent::default() });
    window.run_until_parked();

    // Assert
    assert_eq!(scroll_bar_of_the_short_page, None);
    let bar = drawn(&mut window, "options-page-scroll-bar");
    assert!(bar.left() > page.center().x && bar.bottom() <= parts_before[3].top(), "{bar:?}");
    assert_eq!((was_visible, is_visible(&mut window)), (false, true));
    assert_eq!(PARTS.map(|part| drawn(&mut window, part)), parts_before);
    click(&mut window, &control(IS_DEEP.name));
    assert_eq!(shell.shown(&IS_DEEP), (Some(true), Some(true)));
}

/// Covers OPTIONS-041: a button runs its command, with a click and with the keys, and does nothing when that is not implemented.
#[test]
fn simulate_click_when_a_button_or_link_is_clicked_should_run_its_command() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.last");

    // Act
    press(&mut window, "tab space");
    let after_space = shell.run_count.get();
    press(&mut window, "enter");
    let after_enter = shell.run_count.get();
    click(&mut window, "options-button-Count again");

    // Assert
    assert_eq!((after_space, after_enter, shell.run_count.get()), (1, 2, 3), "Enter presses the focused button, not OK");
    assert_eq!(shell.shell.context.windows().len(), 2, "the window stays open");
}

/// Covers OPTIONS-020, OPTIONS-022 and OPTIONS-025: a click selects, a click on the chevron or a double click expands and collapses and leaves the page.
#[test]
fn simulate_click_when_rows_of_the_tree_are_clicked_should_select_or_expand_them() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let is_expanded = |id: &str| shell.entry(id).get("isExpanded") == Some(&json!(true));
    let chevron_of = |bounds: Bounds<Pixels>| point(bounds.left() + px(10.0), bounds.center().y);

    // Act
    let beta = row(&shell, &mut window, "beta");
    window.simulate_click(chevron_of(beta), Modifiers::none());
    window.run_until_parked();
    let after_the_chevron = (is_expanded("beta"), shell.window_field("selected"));
    let last = row(&shell, &mut window, "beta.last").center();
    window.simulate_click(last, Modifiers::none());
    window.run_until_parked();
    let after_a_click = shell.window_field("page");
    double_click(&shell, &mut window, "alpha");
    let after_a_double_click = is_expanded("alpha");

    // Assert
    assert_eq!(after_the_chevron, (true, json!("alpha.general")));
    assert_eq!(after_a_click, json!("beta.last"));
    assert!(!after_a_double_click, "the section was expanded before");
}

/// Covers OPTIONS-065 and OPTIONS-066: the tree has the focus when the window opens, and its keys.
#[test]
fn simulate_keystrokes_when_the_tree_has_the_focus_should_move_through_it() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let cases = [
        ("down", "alpha.restarting", "alpha.restarting"),
        ("down", "beta", "beta.deep.long"),
        ("right", "beta", "beta.deep.long"),
        ("down", "beta.deep", "beta.deep.long"),
        ("left", "beta", "beta.deep.long"),
        ("left", "beta", "beta.deep.long"),
        ("down", "gamma", "gamma"),
        ("home", "alpha", "alpha.general"),
        ("up", "alpha", "alpha.general"),
        ("end", "gamma", "gamma"),
        ("up", "beta", "beta.deep.long"),
    ];

    for (index, (key, selected, page)) in cases.into_iter().enumerate() {
        // Act
        press(&mut window, key);

        // Assert
        assert_eq!(shell.window_field("selected"), json!(selected), "step {index}: {key}");
        if page != "gamma" {
            assert_eq!(shell.window_field("page"), json!(page), "step {index}: {key}");
        }
    }
    assert_eq!(shell.entry("beta").get("isExpanded"), Some(&json!(false)), "Left collapsed it");
}

/// Covers OPTIONS-024: the tree scrolls by itself to the row that the keys select, and has a scroll bar only when its rows do not fit.
#[test]
fn simulate_keystrokes_when_the_tree_has_more_rows_than_fit_should_scroll_to_the_selected_one() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut first_window) = shell.open_windows("alpha.general");
    let bar_at_first = bounds_of(&mut first_window, "tree-scroll-bar");
    shell.run("options.cancel", &[]);
    let registered: Result<Vec<()>, RegistrationError> = shell
        .shell
        .context
        .update(|app| (0..60).map(|index| register_options_entry(app, entry_of(format!("more.{index}").leak(), "More", None, Some(1_000 + index)))).collect());
    let mut window = shell.open_window("alpha.general");

    // Act
    press(&mut window, "end");

    // Assert
    assert!(registered.is_ok(), "{registered:?}");
    assert_eq!((bar_at_first, shell.window_field("selected")), (None, json!("more.59")));
    let (tree, bar, last) = (drawn(&mut window, "options-tree"), drawn(&mut window, "tree-scroll-bar"), row(&shell, &mut window, "more.59"));
    assert!(last.top() >= tree.top() && last.bottom() <= tree.bottom(), "{last:?} in {tree:?}");
    assert!(bar.right() <= tree.right() && bar.left() > tree.center().x && bar.right() >= last.right(), "{bar:?} in {tree:?}");
}

/// Covers OPTIONS-065 and OPTIONS-066: Tab goes through the controls from top to bottom, then to OK and Cancel; Space switches, Enter presses OK or the focused
/// button.
#[test]
fn simulate_keystrokes_when_tab_is_pressed_should_go_through_the_controls_from_top_to_bottom() {
    let cases = [
        ("the first control", "tab space", Some(&IS_ON), false),
        ("the next one, which the first has enabled", "tab space tab space", Some(&IS_LOUD), false),
        ("and back", "tab tab shift-tab space", Some(&IS_ON), false),
        ("back to the tree", "tab shift-tab down", None, false),
        ("Enter on a check box", "tab space enter", None, true),
        ("Enter in the tree", "tab space shift-tab enter", None, true),
    ];
    for (case, keys, switched, is_accepted) in cases {
        // Arrange
        let mut shell = OptionsShell::new().expect("the shell can be set up");
        let (_main_window, mut window) = shell.open_windows("alpha.general");
        let is_changed_at_first = switched.map(|setting| shell.shown(setting).1);

        // Act
        press(&mut window, keys);

        // Assert
        if let Some(setting) = switched {
            assert_eq!((is_changed_at_first, shell.shown(setting).1), (Some(Some(false)), Some(true)), "{case}");
        }
        assert_eq!((shell.window_state().is_null(), shell.in_force(&IS_ON)), (is_accepted, is_accepted), "{case}");
        if case == "back to the tree" {
            assert_eq!(shell.window_field("page"), json!("alpha.restarting"), "{case}");
        }
    }
}

/// Covers OPTIONS-065 and the edge case of the focus: Tab leaves out what is red, the search box too, so every stop is a control that does something.
#[test]
fn simulate_keystrokes_when_tab_goes_through_the_window_should_leave_out_what_is_red() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");

    // Act
    press(&mut window, "tab tab tab space");
    let tracking = shell.shown(&IS_TRACKING);
    press(&mut window, "shift-tab space");
    let large = shell.shown(&IS_LARGE);
    press(&mut window, "shift-tab shift-tab down");

    // Assert
    assert_eq!((tracking, large), ((Some(true), Some(true)), (Some(false), Some(true))), "only the red box Make it round is between the two");
    assert_eq!(shell.window_field("page"), json!("alpha.restarting"), "the tree comes before the first control, and not the search box");
}

/// Covers the same for a red link: after the button above it comes OK.
#[test]
fn simulate_keystrokes_when_a_red_link_is_the_last_thing_on_the_page_should_go_from_the_button_above_it_to_ok() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");

    // Act
    press(&mut window, "tab tab tab tab space");
    let run_count = shell.run_count.get();
    press(&mut window, "tab enter");

    // Assert
    assert_eq!(run_count, 1, "the fourth stop is the button");
    assert!(shell.window_state().is_null(), "OK has the focus after it, and not the red link");
}

/// Covers the edge case of the focus: the page scrolls by itself until the control that gets the focus can be seen whole, in both directions.
#[test]
fn simulate_keystrokes_when_the_focus_moves_out_of_view_should_scroll_to_the_control() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.deep.long");
    let deep = control(IS_DEEP.name);
    let is_in_view = |drawn_window: &mut VisualTestContext| {
        let page = drawn(drawn_window, "options-page");
        bounds_of(drawn_window, &deep).is_some_and(|shown| shown.top() >= page.top() && shown.bottom() <= page.bottom())
    };
    let at_first = is_in_view(&mut window);

    // Act
    press(&mut window, "tab");

    // Assert
    assert!(!at_first, "the control starts out of view");
    assert!(is_in_view(&mut window), "the page has not scrolled to the control");
    press(&mut window, "space");
    assert_eq!(shell.shown(&IS_DEEP), (Some(true), Some(true)), "it has the focus");
}

/// Covers OPTIONS-065 and OPTIONS-066: after the last control come OK and Cancel, which Enter and Space press when they have the focus.
#[test]
fn simulate_keystrokes_when_the_focus_is_on_a_button_of_the_window_should_press_that_button() {
    for (keys, is_accepted) in [("tab enter", true), ("tab space", true), ("tab tab enter", false), ("tab tab space", false)] {
        // Arrange
        let mut shell = OptionsShell::new().expect("the shell can be set up");
        let (_main_window, mut window) = shell.open_windows("beta.last");
        press(&mut window, "tab tab space");
        let choice = shell.shown(&IS_LATE);

        // Act
        press(&mut window, keys);

        // Assert
        assert_eq!(choice, (Some(true), Some(true)), "the last control of the page has the focus");
        assert_eq!((shell.window_state(), shell.in_force(&IS_LATE)), (Value::Null, is_accepted), "{keys}");
    }
}

/// Covers OPTIONS-066 with the rule of QUESTION-026: a key that was down when the window opened presses nothing in it.
#[test]
fn simulate_event_when_a_key_is_held_since_before_the_window_opened_should_not_close_it() {
    for key in ["enter", "escape", "space"] {
        // Arrange
        let mut shell = OptionsShell::new().expect("the shell can be set up");
        let (_main_window, mut window) = shell.open_windows("alpha.general");

        // Act
        for _ in 0..3 {
            let keystroke = Keystroke { key: key.to_owned(), ..Keystroke::default() };
            window.simulate_event(KeyDownEvent { keystroke, is_held: true, prefer_character_input: false });
        }
        window.run_until_parked();

        // Assert
        assert_ne!(shell.window_state(), Value::Null, "{key}");
    }
}

/// Covers OPTIONS-060 for stage 1: the search box is there and takes no input, and Ctrl+E does nothing that changes the window.
#[test]
fn simulate_keystrokes_when_the_search_box_is_used_should_change_nothing_yet() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let before = shell.window_state();

    // Act
    click(&mut window, "options-search-box");
    window.simulate_input("tab");
    press(&mut window, "ctrl-e");
    window.simulate_input("beta");
    window.run_until_parked();

    // Assert
    assert_eq!(shell.window_state(), before);
    assert_eq!(shell.shell.context.windows().len(), 2);
}

/// Covers OPTIONS-005: neither the main window nor a floating one takes clicks or keys while the window is open, and both do again afterwards.
#[test]
fn simulate_event_when_the_window_is_open_should_do_nothing_in_the_other_windows() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let mut main_window = shell.shell.open_window();
    let (first, second) = (shell.shell.open("options-first.txt"), shell.shell.open("options-second.txt"));
    shell.shell.change(&second);
    let before = shell.shell.context.windows();
    shell.run(FLOAT.as_str(), &[("toolWindow", EXPLORER.as_str())]);
    let floating = shell.shell.context.windows().into_iter().find(|handle| !before.contains(handle)).expect("the tool window floats");
    let mut floating = VisualTestContext::from_window(floating, &shell.shell.context);
    let save_all = drawn(&mut main_window, "file.save-all-button").center();
    let close_button = point(floating.update(|window, _| window.viewport_size().width) - px(10.0), px(10.0));
    let mut window = shell.open_window("alpha.general");
    let is_explorer_open = |open_shell: &OptionsShell| open_shell.shell.context.read(|app| open_shell.shell.docking.read(app).layout().is_open(EXPLORER));
    let mut use_windows = || {
        main_window.simulate_click(save_all, Modifiers::none());
        main_window.simulate_keystrokes("ctrl-f6");
        floating.simulate_click(close_button, Modifiers::none());
        floating.run_until_parked();
    };

    // Act
    use_windows();
    let while_open = (shell.shell.tabs().1, shell.shell.changes_and_saves(&second), is_explorer_open(&shell));
    press(&mut window, "escape");
    use_windows();

    // Assert
    assert_eq!(while_open, (Some(second.clone()), Some((true, 0)), true));
    assert_eq!((shell.shell.tabs().1, shell.shell.changes_and_saves(&second), is_explorer_open(&shell)), (Some(first), Some((false, 1)), false));
}

/// Covers OPTIONS-005: what happens behind the window goes on, and the window stays as it is.
#[test]
fn run_when_the_window_is_open_should_go_on_working_behind_it() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let before = shell.window_state();

    // Act
    let document = shell.shell.open("options-behind.txt");
    shell.shell.change(&document);
    shell.run("file.save-all", &[]);
    press(&mut window, "tab space");

    // Assert
    assert_eq!(shell.shell.changes_and_saves(&document), Some((false, 1)));
    assert_ne!(shell.window_state(), before, "the window still takes the keys");
    assert_eq!(shell.shown(&IS_ON), (Some(true), Some(true)));
}

/// Covers OPTIONS-010: in the Dark theme no surface of the window is light, whatever page is shown, and the window follows the theme.
#[test]
fn open_when_the_theme_is_dark_should_paint_no_light_surface_and_follow_another_theme() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let surfaces = |painted_window: &mut VisualTestContext| {
        let (quads, scale_factor) = painted_window.update(|drawn_window, _| (drawn_window.painted_quads(), drawn_window.scale_factor()));
        let is_large = |bounds: Bounds<ScaledPixels>| bounds.size.width.0 / scale_factor > 20.0 && bounds.size.height.0 / scale_factor > 10.0;
        quads
            .into_iter()
            .filter(|quad| is_large(quad.bounds.intersect(&quad.content_mask.bounds)))
            .filter_map(|quad| quad.background.as_solid())
            .filter(|color| color.a > 0.0)
            .collect::<Vec<_>>()
    };
    let pink = ThemeColor::rgb(0xF0, 0x10, 0xF0);

    for page in ["alpha.general", "beta.deep.long", "gamma"] {
        // Act
        shell.open_at(page);
        window.run_until_parked();
        let painted = surfaces(&mut window);

        // Assert
        assert!(!painted.is_empty(), "{page}");
        assert!(painted.iter().all(|color| color.l < 0.5), "{page}: {painted:?}");
    }

    // Act
    shell.shell.context.update(|app: &mut App| {
        let mut theme = Theme::dark();
        theme.colors.dialog_fill = pink;
        app.set_global(ActiveTheme(theme));
    });
    window.run_until_parked();

    // Assert
    assert!(surfaces(&mut window).contains(&to_color(pink)), "the open window follows the theme");
    assert_eq!(shell.window_field("selected"), json!("gamma"));
}

/// Covers OPTIONS-040, THEMEDARK-241 and THEMEDARK-242: lines of the theme around the tree and around each group of the page.
#[test]
fn open_when_a_page_has_groups_should_frame_them_and_the_tree() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let colors = Theme::dark().colors;

    // Act
    let (quads, scale_factor) = window.update(|drawn_window, _| (drawn_window.painted_quads(), drawn_window.scale_factor()));

    // Assert
    // gpui paints each side of a frame by itself.
    let framed = |color: ThemeColor| -> Vec<(Pixels, Pixels)> {
        let frames = quads.iter().filter(|quad| quad.border_color == to_color(color));
        let mut edges: Vec<(Pixels, Pixels)> = frames.map(|quad| (px(quad.bounds.top().0 / scale_factor), px(quad.bounds.bottom().0 / scale_factor))).collect();
        edges.dedup();
        edges
    };
    let is_around =
        |frames: &[(Pixels, Pixels)], inside: Bounds<Pixels>| frames.iter().filter(|(top, bottom)| *top <= inside.top() && *bottom >= inside.bottom()).count();
    let [loud, large, precise] = [&IS_LOUD, &IS_LARGE, &IS_PRECISE].map(|setting| drawn(&mut window, &control(setting.name)));
    let first_row = row(&shell, &mut window, "alpha");
    let groups = framed(colors.options_group_border);
    assert_eq!(is_around(&framed(colors.options_tree_border), first_row), 1, "the tree");
    assert_eq!([loud, large, precise].map(|inside| is_around(&groups, inside)), [0, 1, 1], "a setting outside a group and two in groups: {groups:?}");
}

/// Covers OPTIONS-067 and THEMEDARK-245: the outline goes with the focus.
#[test]
fn simulate_keystrokes_when_the_focus_moves_should_paint_the_outline_around_the_control() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    let outline = to_color(Theme::dark().colors.focus_outline);
    let is_outlined = |painted_window: &mut VisualTestContext| {
        let whole = drawn(painted_window, &control(IS_ON.name));
        let (quads, scale_factor) = painted_window.update(|drawn_window, _| (drawn_window.painted_quads(), drawn_window.scale_factor()));
        quads.into_iter().any(|quad| {
            let center = quad.bounds.center();
            quad.border_color == outline && whole.contains(&point(px(center.x.0 / scale_factor), px(center.y.0 / scale_factor)))
        })
    };

    // Act
    let at_first = is_outlined(&mut window);
    press(&mut window, "tab");
    let with_the_focus = is_outlined(&mut window);
    press(&mut window, "tab");
    let afterwards = is_outlined(&mut window);

    // Assert
    assert_eq!((at_first, with_the_focus, afterwards), (false, true, false));
}

/// Covers OPTIONS-043 on the screen: a value that changes elsewhere is drawn again, and the focus stays.
#[test]
fn set_when_a_setting_changes_elsewhere_should_leave_the_focus_in_the_window() {
    // Arrange
    let mut shell = OptionsShell::new().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("alpha.general");
    press(&mut window, "tab");

    // Act
    shell.shell.context.update(|app| SettingsRegistry::set(app, &IS_LARGE, false));
    window.run_until_parked();
    press(&mut window, "space");

    // Assert
    assert_eq!((shell.shown(&IS_LARGE), shell.shown(&IS_ON)), ((Some(false), Some(false)), (Some(true), Some(true))));
}

/// Covers OPTENV-024, OPTIONS-041 and THEMEDARK-341: a number box and a list stand right of their labels, in one line with the boxes of the rows that follow
/// them, and have their sizes.
#[test]
fn open_when_a_page_has_boxes_should_draw_them_right_of_their_labels_in_one_line() {
    // Arrange
    let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");

    // Act
    let (_main_window, mut window) = shell.open_windows("beta.boxes");

    // Assert
    let page = drawn(&mut window, "options-page");
    let lists = [TONE.name, PLANNED_CHOICE_LABEL].map(|name| drawn(&mut window, &box_of(name)));
    let numbers = [LEVEL.name, REACH.name, PLANNED_NUMBER_LABEL].map(|name| drawn(&mut window, &box_of(name)));
    let labels = [TONE.name, LEVEL.name, REACH.name].map(|name| drawn(&mut window, &format!("options-label-{name}")));
    let is_close = |first: Pixels, second: Pixels| (first - second).abs() <= px(TOLERANCE);
    for number in numbers {
        assert!(is_close(number.size.width, px(30.0)) && is_close(number.size.height, px(21.0)), "a number box is 30 px by 21 px: {number:?}");
    }
    let [tone, shape] = lists;
    let [level, reach, rounds] = numbers;
    assert!(is_close(tone.size.height, px(21.0)) && is_close(shape.size.height, px(21.0)), "{lists:?}");
    assert!(tone.size.width > level.size.width * 3.0, "a list is as wide as its longest entry needs: {tone:?}");
    assert!(is_close(tone.left(), shape.left()), "the lists start in one line: {lists:?}");
    assert!(is_close(level.left(), reach.left()) && is_close(reach.left(), rounds.left()), "the number boxes start in one line: {numbers:?}");
    assert!(is_close(reach.top() - level.top(), px(25.0)) && is_close(rounds.top() - reach.top(), px(25.0)), "the rows are 25 px apart: {numbers:?}");
    for (label, its_box) in labels.into_iter().zip([tone, level, reach]) {
        assert!(label.right() <= its_box.left() && label.center().y > its_box.top() && label.center().y < its_box.bottom(), "{label:?} before {its_box:?}");
        assert!(label.left() >= page.left() && its_box.right() <= page.right(), "{label:?} and {its_box:?} in {page:?}");
    }
    assert!(labels[2].left() > labels[1].left(), "a box that depends on a setting stands further in, and its box in line all the same: {labels:?}");
}

/// Covers OPTENV-024, OPTIONS-054 and THEMEDARK-244: typing changes the number at once, wrong input is marked once the focus has left the box, and Enter
/// with wrong input keeps the window open, with the focus in the box and the line that says what is wrong.
#[test]
fn simulate_keystrokes_when_a_number_is_typed_should_take_it_and_mark_wrong_input_after_the_focus_left() {
    // Arrange
    let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.boxes");
    let (level_box, message) = (box_of(LEVEL.name), format!("options-message-{}", LEVEL.name));
    let colors = Theme::dark().colors;
    let retype = |shown: &mut VisualTestContext, text: &str| {
        press(shown, "ctrl-a");
        shown.simulate_input(text);
        shown.run_until_parked();
    };

    // Act
    click(&mut window, &level_box);
    retype(&mut window, "12");
    let typed = (shell.control_field(LEVEL.name, "value"), border_of(&mut window, &level_box));
    retype(&mut window, "99");
    let while_focused = (shell.control_field(LEVEL.name, "value"), bounds_of(&mut window, &message).is_some());
    press(&mut window, "tab");
    let after_tab = (bounds_of(&mut window, &message).is_some(), border_of(&mut window, &level_box));
    press(&mut window, "shift-tab enter");
    let after_enter = (shell.window_state().is_null(), bounds_of(&mut window, &message).is_some(), shell.level_in_force(&LEVEL));
    press(&mut window, "backspace");
    let corrected = (shell.control_field(LEVEL.name, "value"), bounds_of(&mut window, &message).is_some());
    press(&mut window, "enter");

    // Assert
    assert_eq!(typed, (json!(12), Some(to_color(colors.focus_outline))), "THEMEDARK-245");
    assert_eq!(while_focused, (json!("99"), false), "nothing is marked while the user types");
    assert_eq!(after_tab, (true, Some(to_color(colors.options_wrong_input_border))));
    assert_eq!(after_enter, (false, true, 10), "the window stays open, says what is wrong, and saves nothing");
    assert_eq!(corrected, (json!(9), false), "the focus is in the box again");
    assert!(shell.window_state().is_null(), "Enter in the box presses OK");
    assert_eq!(shell.level_in_force(&LEVEL), 9);
}

/// Covers OPTIONS-054 and OPTENV-024: OK with wrong input on a page that is not shown goes to that page, gives its box the focus and scrolls until the box can
/// be seen, also when the box stands below what fits in the window.
#[test]
fn simulate_keystrokes_when_enter_meets_wrong_input_far_down_another_page_should_show_its_box_with_the_focus() {
    // Arrange
    let mut shell = OptionsShell::with_a_sunk_box().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.sunk");
    let depth_box = box_of(DEPTH.name);
    let is_in_view = |drawn_window: &mut VisualTestContext| {
        let page = drawn(drawn_window, "options-page");
        bounds_of(drawn_window, &depth_box).is_some_and(|shown| shown.top() >= page.top() && shown.bottom() <= page.bottom())
    };
    let at_first = is_in_view(&mut window);
    let typed = shell.set(DEPTH.name, "deep");
    shell.run("options.select-page", &[("page", "beta.boxes")]);
    window.run_until_parked();

    // Act
    press(&mut window, "enter");

    // Assert
    assert!(!at_first, "the box starts out of view");
    assert_eq!(typed, CommandOutcome::Completed);
    assert_eq!(shell.window_field("page"), json!("beta.sunk"), "the window stays open at the page with the wrong input");
    assert!(is_in_view(&mut window), "the page has not scrolled to the box");
    press(&mut window, "ctrl-a");
    window.simulate_input("7");
    window.run_until_parked();
    assert_eq!(shell.control_field(DEPTH.name, "value"), json!(7), "the focus is in the box");
}

/// Covers OPTENV-024: what the user types into a number box stays as it was typed, also when it means a number that is written in another way.
#[test]
fn simulate_input_when_a_number_is_typed_with_a_zero_before_it_should_leave_it_as_typed() {
    // Arrange
    let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.boxes");
    click(&mut window, &box_of(LEVEL.name));
    press(&mut window, "ctrl-a");

    // Act
    window.simulate_input("07");
    window.run_until_parked();
    let taken = shell.control_field(LEVEL.name, "value");
    window.simulate_input("1");
    window.run_until_parked();

    // Assert
    assert_eq!(taken, json!(7));
    assert_eq!(shell.control_field(LEVEL.name, "value"), json!("071"), "the box still held 07 when the next digit came");
}

/// Covers OPTIONS-043 and OPTENV-024: a number that changes elsewhere while the window is open stands in its box, and the user types on behind it.
#[test]
fn set_when_a_number_changes_elsewhere_should_put_it_in_its_box() {
    // Arrange
    let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.boxes");

    // Act
    shell.shell.context.update(|app| SettingsRegistry::set(app, &LEVEL, TestLevel(20)));
    window.run_until_parked();
    click(&mut window, &box_of(LEVEL.name));
    press(&mut window, "end");
    window.simulate_input("0");
    window.run_until_parked();

    // Assert
    assert_eq!(shell.control_field(LEVEL.name, "value"), json!("200"), "the box held 20 when the user typed behind it");
}

/// Covers OPTENV-024 and OPTIONS-066: Esc in a number box closes the window as Cancel does, and Space is a character of the box like any other.
#[test]
fn simulate_keystrokes_when_esc_is_pressed_in_a_number_box_should_close_the_window_without_keeping_anything() {
    // Arrange
    let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.boxes");
    click(&mut window, &box_of(LEVEL.name));
    press(&mut window, "ctrl-a");
    window.simulate_input("7");
    window.run_until_parked();

    // Act
    press(&mut window, "space");
    let with_a_space = shell.control_field(LEVEL.name, "value");
    press(&mut window, "escape");

    // Assert
    assert_eq!(with_a_space, json!("7 "), "the box takes the space, which makes its input wrong");
    assert!(shell.window_state().is_null());
    assert_eq!(shell.level_in_force(&LEVEL), 10);
}

/// Covers OPTENV-024 and OPTIONS-041: a click on a list opens its entries below it, a click on an entry chooses it, and so do the keys. Opening changes
/// nothing, and a list that is not implemented does not open.
#[test]
fn simulate_click_when_a_list_is_clicked_should_open_it_and_take_the_chosen_entry() {
    // Arrange
    let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.boxes");
    let entry = |index: usize| format!("options-choice-{index}");
    let tone_box = drawn(&mut window, &box_of(TONE.name));

    // Act
    click(&mut window, &box_of(PLANNED_CHOICE_LABEL));
    let is_planned_list_open = bounds_of(&mut window, &entry(0)).is_some();
    click(&mut window, &box_of(TONE.name));
    let entries = [0, 1, 2].map(|index| drawn(&mut window, &entry(index)));
    let while_open = (shell.control_field(TONE.name, "value"), shell.control_field(TONE.name, "isChanged"));
    click(&mut window, &entry(1));
    let after_the_click = (shell.control_field(TONE.name, "value"), bounds_of(&mut window, &entry(0)).is_some());
    press(&mut window, "space down enter");
    let after_the_keys = (shell.control_field(TONE.name, "value"), bounds_of(&mut window, &entry(0)).is_some());
    press(&mut window, "space escape");

    // Assert
    assert!(!is_planned_list_open, "a red list opens nothing");
    assert_eq!(while_open, (json!("soft"), json!(false)), "opening the list changes nothing");
    assert!(entries[0].top() >= tone_box.bottom() - px(2.0) && entries[0].top() < entries[1].top() && entries[1].top() < entries[2].top(), "{entries:?}");
    assert!((entries[0].left() - tone_box.left()).abs() < px(30.0), "the list hangs below its box: {entries:?}, {tone_box:?}");
    assert_eq!(after_the_click, (json!("hard"), false));
    assert_eq!(after_the_keys, (json!("very-hard"), false));
    assert_eq!((shell.window_field("page"), bounds_of(&mut window, &entry(0)).is_some()), (json!("beta.boxes"), false), "Esc closes the list only");
    assert_eq!(shell.control_field(TONE.name, "isChanged"), json!(true), "OPTIONS-052: the choice waits for OK");
}

/// Covers OPTIONS-065: Tab stops at a list and at a number box that can be used, and leaves out those that are red or disabled.
#[test]
fn simulate_keystrokes_when_tab_goes_through_a_page_with_boxes_should_stop_at_those_that_can_be_used() {
    // Arrange
    let mut shell = OptionsShell::with_boxes().expect("the shell can be set up");
    let (_main_window, mut window) = shell.open_windows("beta.boxes");

    // Act
    press(&mut window, "tab");
    let at_the_list = border_of(&mut window, &box_of(TONE.name));
    press(&mut window, "tab");
    let at_the_number = [TONE.name, LEVEL.name, REACH.name].map(|name| border_of(&mut window, &box_of(name)));
    press(&mut window, "tab enter");

    // Assert
    let colors = Theme::dark().colors;
    let [focused, at_rest] = [colors.focus_outline, colors.dialog_text_box_border].map(|color| Some(to_color(color)));
    assert_eq!(at_the_list, focused);
    assert_eq!(at_the_number, [at_rest, focused, at_rest], "the box that depends on a setting that is off is left out");
    assert!(shell.window_state().is_null(), "after the last box comes OK");
}
