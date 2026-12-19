//! The colors of lines by their kind, and the setting that switches them off (specs/build/output-coloring.md).

use gpui::App;
use rustide_theme::ThemeColor;
use rustide_user_interface::{ActiveTheme, Setting, SettingsRegistry};
use rustide_workspace::OutputLineKind;

/// Whether the lines of an output have the colors of their kinds (OUTCOLOR-006).
pub const COLORS_LINES: Setting<bool> = Setting {
    name: "output.color-lines",
    default: true,
    description: "Whether lines in the Output window have colors by what they are, such as errors and warnings. Otherwise all text has the same color.",
};

/// Returns the color that a line of `kind` has now: that of its kind, or the one of all text while the user has switched the colors off (OUTCOLOR-001).
pub fn line_color(kind: OutputLineKind, app: &App) -> ThemeColor {
    let colors = ActiveTheme::of(app).colors;
    if !SettingsRegistry::get(app, &COLORS_LINES) {
        return colors.output_text;
    }
    match kind {
        OutputLineKind::BuildMessage => colors.output_build_message,
        OutputLineKind::BuildText => colors.output_build_text,
        OutputLineKind::Error => colors.output_error,
        OutputLineKind::Warning => colors.output_warning,
        OutputLineKind::Information => colors.output_information,
        OutputLineKind::FirstCustom => colors.output_first_custom,
        OutputLineKind::SecondCustom => colors.output_second_custom,
        OutputLineKind::ThirdCustom => colors.output_third_custom,
        OutputLineKind::FourthCustom => colors.output_fourth_custom,
    }
}
