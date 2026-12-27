//! Integration tests for the settings that say how far the wheel and a touchpad scroll an editor (EDITOR-040, OPTEDITOR-002).

use gpui::{Modifiers, Pixels, Point, ScrollDelta, ScrollEvent, point, px};
use rustide_commands::CommandOutcome;
use rustide_user_interface::StateRegistry;
use serde_json::{Value, json};

use crate::{
    editor_options::contents_of_page,
    horizontal_scroll_bar::wide_shell,
    split_editor::bounds,
    text_surface_shell::{SurfaceShell, numbered_lines},
};

/// How many lines one step of the wheel scrolls.
const VERTICAL: &str = "editor.vertical-scrolling-sensitivity";

/// How many characters one step of the wheel scrolls to the side.
const HORIZONTAL: &str = "editor.horizontal-scrolling-sensitivity";

/// What an operating system reports for one step of the wheel towards the user, as long as nobody has changed it there.
const STEP: f32 = -3.0;

/// Returns how many lines and columns the document is scrolled down and to the right.
fn scrolled(shell: &SurfaceShell) -> (f32, f32) {
    shell.read(|surface, app| surface.scroll_place(app).map_or((f32::NAN, f32::NAN), |place| (place.rows(), place.columns())))
}

/// Scrolls the text in the middle of the window by `delta` with `modifiers` held, and returns how far that went, in lines and in columns.
fn scroll(shell: &mut SurfaceShell, delta: ScrollDelta, modifiers: Modifiers) -> (f32, f32) {
    let before = scrolled(shell);
    let position = bounds(shell, "editor-text-area").center();
    shell.window.simulate_event(ScrollEvent { position, delta, modifiers, ..ScrollEvent::default() });
    shell.draw();
    let after = scrolled(shell);
    (after.0 - before.0, after.1 - before.1)
}

/// Returns whether the options window is open.
fn is_window_open(shell: &SurfaceShell) -> bool {
    shell.fixture.context.read(|app| StateRegistry::read(app, "options.window")).is_some_and(|window| !window.is_null())
}

/// Returns the value of the setting `name` that counts now.
fn value_in_force(shell: &SurfaceShell, name: &str) -> Value {
    let settings = shell.fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    let setting = settings.as_array().and_then(|listed| listed.iter().find(|setting| setting.get("name") == Some(&json!(name))));
    setting.and_then(|found| found.get("value")).cloned().unwrap_or(Value::Null)
}

/// Returns `x` and `y` as a distance on the touchpad.
fn pixels(x: f32, y: f32) -> ScrollDelta {
    let distance: Point<Pixels> = point(px(x), px(y));
    ScrollDelta::Pixels(distance)
}

/// Returns whether two distances are the same.
fn is_same(first: (f32, f32), second: (f32, f32)) -> bool {
    (first.0 - second.0).abs() < 0.01 && (first.1 - second.1).abs() < 0.01
}

/// Covers EDITOR-040: one step of the wheel scrolls as many lines as the setting says, three as long as nobody has chosen, and an open editor follows at once.
#[test]
fn vertical_sensitivity_when_changed_should_scroll_that_many_lines_for_each_step() {
    // Arrange
    let mut shell = SurfaceShell::new("Long.txt", &numbered_lines(2_000)).expect("the window can be opened");
    let step = ScrollDelta::Lines(point(0.0, STEP));

    // Act
    let by_default = scroll(&mut shell, step, Modifiers::none());

    // Assert
    assert!(is_same(by_default, (3.0, 0.0)), "{by_default:?}");
    for (value, lines) in [(1, 1.0), (7, 7.0), (100, 100.0), (3, 3.0)] {
        shell.fixture.choose_setting(VERTICAL, json!(value));
        let distance = scroll(&mut shell, step, Modifiers::none());
        assert!(is_same(distance, (lines, 0.0)), "{value}: {distance:?}");
    }
}

/// Covers EDITOR-040: to the side it is the other setting that counts, for a wheel that tilts and for Shift with the wheel. Some systems report the latter as
/// scrolling to the side already.
#[test]
fn horizontal_sensitivity_when_changed_should_scroll_that_many_characters_for_each_step() {
    let ways = [
        ("the wheel tilts", point(STEP, 0.0), Modifiers::none()),
        ("Shift, reported as down", point(0.0, STEP), Modifiers::shift()),
        ("Shift, reported as to the side", point(STEP, 0.0), Modifiers::shift()),
    ];
    for (way, step, modifiers) in ways {
        // Arrange
        let mut shell = wide_shell("above-bottom-bar").expect("the window can be opened");
        shell.fixture.choose_setting(VERTICAL, json!(50));

        // Act
        let by_default = scroll(&mut shell, ScrollDelta::Lines(step), modifiers);

        // Assert
        assert!(is_same(by_default, (0.0, 10.0)), "{way}: {by_default:?}");
        for (value, characters) in [(1, 1.0), (4, 4.0), (10, 10.0)] {
            shell.fixture.choose_setting(HORIZONTAL, json!(value));
            let distance = scroll(&mut shell, ScrollDelta::Lines(step), modifiers);
            assert!(is_same(distance, (0.0, characters)), "{way}, {value}: {distance:?}");
        }
    }
}

/// Covers EDITOR-040: on a touchpad the text goes along with the fingers by default, and with a greater number farther in proportion.
#[test]
fn touchpad_when_the_sensitivities_change_should_scroll_in_proportion() {
    // Arrange
    let mut shell = wide_shell("above-bottom-bar").expect("the window can be opened");
    shell.fixture.choose_setting(VERTICAL, json!(3));
    let across = scroll(&mut shell, pixels(-20.0, 0.0), Modifiers::none());

    // Act
    shell.fixture.choose_setting(HORIZONTAL, json!(20));
    let farther_across = scroll(&mut shell, pixels(-20.0, 0.0), Modifiers::none());
    let mut long = SurfaceShell::new("Long.txt", &numbered_lines(2_000)).expect("the window can be opened");
    let down = scroll(&mut long, pixels(0.0, -20.0), Modifiers::none());
    long.fixture.choose_setting(VERTICAL, json!(6));
    let farther_down = scroll(&mut long, pixels(0.0, -20.0), Modifiers::none());

    // Assert
    assert!(across.1 > 0.0 && down.0 > 0.0, "{across:?}, {down:?}");
    assert!(is_same(farther_across, (0.0, across.1 * 2.0)), "{farther_across:?} after {across:?}");
    assert!(is_same(farther_down, (down.0 * 2.0, 0.0)), "{farther_down:?} after {down:?}");
}

/// Covers EDITOR-040 and OPTIONS-054: on the page both take a number from 1 to 100. With anything else in a box, OK changes nothing and the window stays open.
#[test]
fn options_page_when_the_sensitivities_are_changed_should_take_numbers_from_1_to_100() {
    // Arrange
    let mut shell = SurfaceShell::new("Long.txt", &numbered_lines(2_000)).expect("the window can be opened");
    let step = ScrollDelta::Lines(point(0.0, STEP));
    contents_of_page(&shell.fixture, "text-editor.advanced").expect("the page opens");

    // Act
    let after_wrong_input = ["0", "101", "-3", "many"].map(|value| {
        shell.run("options.set-value", &[("setting", VERTICAL), ("value", value)]);
        shell.run("options.accept", &[]);
        (is_window_open(&shell), value_in_force(&shell, VERTICAL))
    });
    let taken = [(VERTICAL, "5"), (HORIZONTAL, "100")].map(|(name, value)| shell.fixture.run("options.set-value", &[("setting", name), ("value", value)]));
    shell.run("options.accept", &[]);

    // Assert
    assert_eq!(after_wrong_input, [(); 4].map(|()| (true, json!(3))));
    assert_eq!(taken, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(!is_window_open(&shell));
    let distance = scroll(&mut shell, step, Modifiers::none());
    assert!(is_same(distance, (5.0, 0.0)), "{distance:?}");
}

/// Covers EDITOR-040: a number in the settings file that makes no sense counts as the default.
#[test]
fn vertical_sensitivity_when_it_makes_no_sense_should_be_the_default() {
    // Arrange
    let mut shell = SurfaceShell::new("Long.txt", &numbered_lines(2_000)).expect("the window can be opened");
    let cases: [Value; 4] = [json!(0), json!(101), json!("three"), json!(2.5)];

    for value in cases {
        // Act
        shell.fixture.choose_setting(VERTICAL, value.clone());
        let distance = scroll(&mut shell, ScrollDelta::Lines(point(0.0, STEP)), Modifiers::none());

        // Assert
        assert!(is_same(distance, (3.0, 0.0)), "{value}: {distance:?}");
    }
}
