//! Integration tests for the colors of the lines in [`rustide_output_window::OutputWindow`], as far as no pattern decides them (specs/build/output-coloring.md,
//! stage 1).

use std::{cell::Cell, path::Path, rc::Rc};

use gpui::Window;
use rustide_output_window::{COLORS_LINES, line_color};
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::{ActiveTheme, SettingsRegistry};
use rustide_workspace::{OutputLineKind, Severity};
use serde_json::{Value, json};

use crate::output_window_shell::{OutputWindowShell, message, numbered, plain};

/// A function that reads one color token from a theme's colors.
type ColorToken = fn(&ThemeColors) -> ThemeColor;

/// Every kind with the token of its color (OUTCOLOR-001, OUTCOLOR-070).
const KINDS: [(OutputLineKind, ColorToken); 9] = [
    (OutputLineKind::BuildMessage, |colors| colors.output_build_message),
    (OutputLineKind::BuildText, |colors| colors.output_build_text),
    (OutputLineKind::Error, |colors| colors.output_error),
    (OutputLineKind::Warning, |colors| colors.output_warning),
    (OutputLineKind::Information, |colors| colors.output_information),
    (OutputLineKind::FirstCustom, |colors| colors.output_first_custom),
    (OutputLineKind::SecondCustom, |colors| colors.output_second_custom),
    (OutputLineKind::ThirdCustom, |colors| colors.output_third_custom),
    (OutputLineKind::FourthCustom, |colors| colors.output_fourth_custom),
];

/// Returns the color that a line of each kind has now, in the order of [`KINDS`].
fn colors_now(shell: &OutputWindowShell) -> Vec<ThemeColor> {
    shell.context.read(|app| KINDS.iter().map(|(kind, _)| line_color(*kind, app)).collect())
}

/// Returns the colors of the active theme.
fn theme_colors(shell: &OutputWindowShell) -> ThemeColors {
    shell.context.read(|app| ActiveTheme::of(app).colors)
}

/// Covers OUTCOLOR-001, OUTCOLOR-006, OUTCOLOR-070 and OUTCOLOR-080: each kind has its color, unless the setting is off; then all text has one.
#[test]
fn line_color_when_the_setting_changes_should_be_that_of_the_kind_or_of_all_text() {
    // Arrange
    let shell = OutputWindowShell::new().expect("the shell can be set up");
    let colors = theme_colors(&shell);
    let of_the_kinds: Vec<ThemeColor> = KINDS.iter().map(|(_, token)| token(&colors)).collect();
    let by_default = colors_now(&shell);

    for (is_on, expected) in [(false, vec![colors.output_text; KINDS.len()]), (true, of_the_kinds.clone())] {
        // Act
        shell.context.update(|app| SettingsRegistry::set(app, &COLORS_LINES, is_on));

        // Assert
        assert_eq!(colors_now(&shell), expected, "output.color-lines: {is_on}");
    }
    assert_eq!(by_default, of_the_kinds, "lines have colors until the user switches them off");
}

/// Covers OUTCOLOR-080: the setting has its name and default, and describes itself.
#[test]
fn create_when_called_should_register_the_setting_for_the_colors() {
    // Arrange
    let shell = OutputWindowShell::new().expect("the shell can be set up");

    // Act
    let settings = shell.context.read(SettingsRegistry::settings);

    // Assert
    assert_eq!((COLORS_LINES.name, COLORS_LINES.default), ("output.color-lines", true));
    assert!(settings.iter().any(|(name, description)| *name == COLORS_LINES.name && !description.is_empty()), "settings: {settings:?}");
}

/// Covers OUTCOLOR-007: changing the setting draws the text that is there again, and moves nothing.
#[test]
fn render_when_the_setting_changes_should_draw_the_text_again_at_once() {
    // Arrange
    let (mut shell, _output) = OutputWindowShell::with_lines(numbered(300)).expect("the shell can be set up");
    shell.turn_wheel(20.0);
    shell.window.update(Window::blur);
    shell.settle();
    let count = Rc::new(Cell::new(0_usize));
    let counted = Rc::clone(&count);
    let view = shell.view.clone();
    let _subscription = shell.context.update(|app| app.observe(&view, move |_, _| counted.set(counted.get() + 1)));
    let before = shell.drawn_lines();

    // Act
    shell.context.update(|app| SettingsRegistry::set(app, &COLORS_LINES, false));
    shell.context.run_until_parked();

    // Assert
    assert!(count.get() > 0, "the window was not told");
    assert_eq!(shell.drawn_lines(), before);
}

/// Covers OUTCOLOR-001 to OUTCOLOR-004 and OUTCOLOR-090: the kind of a line and where it comes from. What the text says plays no part.
#[test]
fn output_text_when_read_should_show_the_kind_of_each_line_and_its_source() {
    // Arrange
    let mut shell = OutputWindowShell::new().expect("the shell can be set up");
    let output = shell.register("Example").expect("the name is new");
    let place = Path::new("/shop/ErrorList.cs");
    output.append([
        plain("compiled ErrorList.cs: error, warning, 3 failed"),
        message("kaputt\nnoch eine Zeile", Severity::Error, place, 1, None),
        message("Achtung", Severity::Warning, place, 1, None),
        message("Hinweis", Severity::Message, place, 1, None),
    ]);
    for (kind, _) in KINDS {
        output.append_as(kind, [plain("a line of its own kind")]);
    }

    // Act
    shell.settle();

    // Assert
    let lines = shell.field("lines").as_array().cloned().unwrap_or_default();
    let kinds: Vec<(&Value, &Value)> = lines.iter().map(|line| (&line["kind"], &line["kindSource"])).collect();
    let data = json!("data");
    let expected = ["error", "error", "warning", "information"]
        .into_iter()
        .chain(["buildMessage", "buildText", "error", "warning", "information", "firstCustom", "secondCustom", "thirdCustom", "fourthCustom"])
        .map(|kind| json!(kind))
        .collect::<Vec<Value>>();
    assert_eq!(kinds.first(), Some(&(&json!("buildText"), &Value::Null)), "a line without data is Build Text, and nothing gave it that kind");
    assert_eq!(kinds.get(1..).unwrap_or_default(), expected.iter().map(|kind| (kind, &data)).collect::<Vec<_>>());
    assert_ne!(shell.drawn_lines(), Vec::<usize>::new(), "no line is drawn");
}
