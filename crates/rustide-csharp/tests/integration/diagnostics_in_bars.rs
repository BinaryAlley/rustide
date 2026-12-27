//! Behavior tests for the marks of errors, warnings and messages in the vertical scroll bar (DIAG-060 in specs/editor/diagnostics.md), in a window, with a
//! language host that the test plays.

use gpui::{Bounds, ScaledPixels};
use rustide_commands::CommandOutcome;
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::{ActiveTheme, Setting, to_color};

use crate::{
    diagnostics_drawing::DrawnShell,
    diagnostics_shell::{Diagnostic, SHOW_ERROR_SQUIGGLES},
};

/// The setting for the marks (DIAG-060).
const SHOW_ERRORS_IN_SCROLL_BAR: Setting<bool> = Setting { name: "editor.show-errors-in-scroll-bar", default: true, description: "" };

impl DrawnShell {
    /// Returns where the marks in the vertical scroll bar are, from top to bottom, whose color is `color_of` the theme.
    fn scroll_bar_marks(&mut self, color_of: fn(&ThemeColors) -> ThemeColor) -> Vec<Bounds<ScaledPixels>> {
        let wanted = self.window.update(|_, app| to_color(color_of(&ActiveTheme::of(app).colors)));
        let quads = self.window.update(|drawn, _| drawn.painted_quads());
        let mut marks: Vec<_> = quads.iter().filter(|quad| quad.background.as_solid() == Some(wanted)).map(|quad| quad.bounds).collect();
        marks.sort_by(|first, second| first.top().as_f32().total_cmp(&second.top().as_f32()));
        marks
    }
}

/// Covers DIAG-060 and THEMEDARK-593: each line has one mark of the worst at the right edge of the scroll bar, 5 x 6 pixels, further down for a later line.
#[test]
fn open_file_when_lines_have_diagnostics_should_mark_them_in_the_scroll_bar() {
    // Arrange
    let text = "wrong\n".repeat(200);
    let on_line = |severity, line: usize| Diagnostic::new(severity, line * 6..line * 6 + 5);
    let found = [on_line("error", 20), on_line("message", 20), on_line("warning", 90), on_line("message", 150), on_line("error", 199)];

    // Act
    let mut shell = DrawnShell::new(&text, &found).expect("the file opens");

    // Assert
    let errors = shell.scroll_bar_marks(|colors| colors.error_line);
    let warnings = shell.scroll_bar_marks(|colors| colors.warning_line);
    let messages = shell.scroll_bar_marks(|colors| colors.scroll_bar_message_mark);
    // The message on the line of the first error is painted below that one.
    assert_eq!((errors.len(), warnings.len(), messages.len()), (2, 1, 2));
    assert_eq!(messages.first(), errors.first(), "two marks of one line are not at one place");
    let scale = shell.window.update(|drawn, _| drawn.scale_factor());
    let all: Vec<Bounds<ScaledPixels>> = errors.first().into_iter().chain(&warnings).chain(messages.get(1)).chain(errors.get(1)).copied().collect();
    assert!(all.iter().all(|mark| (mark.size.width.as_f32(), mark.size.height.as_f32()) == (5.0 * scale, 6.0 * scale)), "{all:?}");
    assert!(all.is_sorted_by(|first, second| first.top().as_f32() + 20.0 < second.top().as_f32()), "{all:?}");
    let area = shell.window.debug_bounds("editor-text-area").expect("the text is drawn");
    assert!(all.iter().all(|mark| (mark.right().as_f32() - f32::from(area.right()) * scale).abs() < 1.0), "the marks are not at the right edge of {area:?}");
}

/// Covers DIAG-020 and DIAG-060: a mark moves with its line in the frame of the edit, without an answer, and both panes of a split editor have it.
#[test]
fn insert_text_when_a_line_is_marked_in_the_scroll_bar_should_move_the_mark() {
    // Arrange
    let text = "wrong\n".repeat(100);
    let mut shell = DrawnShell::new(&text, &[Diagnostic::new("error", 300..305)]).expect("the file opens");
    let before = shell.scroll_bar_marks(|colors| colors.error_line);

    // Act
    shell.diagnostics.replace(&(0..0), &"\n".repeat(40));
    shell.draw();

    // Assert
    let after = shell.scroll_bar_marks(|colors| colors.error_line);
    assert_eq!((before.len(), after.len()), (1, 1));
    assert!(before[0].top() < after[0].top(), "the mark did not move: {before:?}, {after:?}");
    assert_eq!(shell.diagnostics.shell.run("window.split-editor"), CommandOutcome::Completed);
    shell.draw();
    assert_eq!(shell.scroll_bar_marks(|colors| colors.error_line).len(), 2, "not every pane has the mark");
}

/// Covers DIAG-060 and OPTEDITOR-008: the marks follow their own setting, not that of the wavy lines.
#[test]
fn set_when_the_setting_of_the_marks_changes_should_hide_and_show_them() {
    // Arrange
    let mut shell = DrawnShell::new(&"wrong\n".repeat(100), &[Diagnostic::new("error", 300..305)]).expect("the file opens");

    for (setting, is_on, expected) in [(&SHOW_ERRORS_IN_SCROLL_BAR, false, 0), (&SHOW_ERRORS_IN_SCROLL_BAR, true, 1), (&SHOW_ERROR_SQUIGGLES, false, 1)] {
        // Act
        shell.diagnostics.choose(setting, is_on);
        shell.draw();

        // Assert
        assert_eq!(shell.scroll_bar_marks(|colors| colors.error_line).len(), expected, "{} is {is_on}", setting.name);
    }
}
