//! The line at the top of a comparison: the arrows, the counts and the options (COMPARE-020 to COMPARE-024).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_text::ComparedSide;
use rustide_theme::{LogicalPixels, Theme, ThemeColor};
use rustide_user_interface::{CommandDispatcher, ToolbarButton, TooltipView, to_color, to_pixels, toolbar_separator};

use crate::{
    ComparisonDocument,
    comparison_modes::{SHOW_OPTIONS, comparison_options_menu},
    comparison_moving::{NEXT_DIFFERENCE, NEXT_DIFFERENCE_ICON, PREVIOUS_DIFFERENCE, PREVIOUS_DIFFERENCE_ICON, READ_AGAIN, in_comparison},
    comparison_options::TOGGLE_IGNORE_TRIM_WHITESPACE,
    comparison_summary::{SUMMARY_ICON, ShownLines, TOGGLE_SUMMARY},
    whole_versions::COMPARING,
};

/// Shows or hides what stages single differences (COMPARE-084), which is not built yet.
const TOGGLE_STAGING_CONTROLS: CommandId = CommandId::new("comparison.toggle-staging-controls");

/// The icon of [`TOGGLE_STAGING_CONTROLS`], a square with a slash (COMPARE-020).
const STAGING_CONTROLS_ICON: &str = "staging-controls";

impl ComparisonDocument {
    /// Returns what the upper line says about the number of differences: that it is not known yet (COMPARE-015), the number, that there are none
    /// (COMPARE-060), or whether versions without a text differ (COMPARE-062).
    pub fn counts_text(&self, app: &App) -> SharedString {
        if let Some(whole) = self.whole_text(app) {
            return whole;
        }
        match self.comparison(app).filter(|_| !self.is_comparing()).map(|comparison| comparison.difference_count()) {
            None => COMPARING.into(),
            Some(0) => "No changes".into(),
            Some(1) => "1 change".into(),
            Some(count) => format!("{count} changes").into(),
        }
    }

    /// Returns what the number of differences says when it is pointed at: how many lines differ only in white space that is ignored (COMPARE-025).
    pub fn counts_tooltip(&self, app: &App) -> Option<SharedString> {
        match self.comparison(app).filter(|_| !self.is_comparing())?.hidden_line_count() {
            0 => None,
            1 => Some("1 more line differs only in white space at its start or end".into()),
            count => Some(format!("{count} more lines differ only in white space at their start or end").into()),
        }
    }

    /// Returns what the button after the counts says while lines are hidden beside other differences (COMPARE-025). Without others the line under the upper
    /// one tells them.
    pub fn hidden_text(&self, app: &App) -> Option<SharedString> {
        let comparison = self.comparison(app).filter(|_| !self.is_comparing())?;
        let hidden = comparison.hidden_line_count();
        (hidden > 0 && comparison.difference_count() > 0).then(|| format!("{hidden} hidden").into())
    }

    /// Returns the line under the upper one that says what differs in equal texts, if there is something (COMPARE-061).
    pub(crate) fn render_message(&self, theme: &Theme, app: &App) -> Option<Div> {
        let line =
            div().debug_selector(|| "comparison-message".to_owned()).flex_none().flex().items_center().px(to_pixels(theme.metrics.comparison_names_inset));
        let show_them = self.lines_hidden_in_equal_texts(app).filter(|hidden| *hidden > 0).map(|_| {
            let button =
                ToolbarButton::without_icon(TOGGLE_IGNORE_TRIM_WHITESPACE, "Show Them", "Count White Space at the Start and End of Lines").keeping_focus();
            div().debug_selector(|| "comparison-show-white-space".to_owned()).child(button)
        });
        self.message(app).map(|message| line.child(message).children(show_them))
    }

    /// Returns the button after the counts that tells how many lines are hidden and shows them (COMPARE-025).
    fn render_hidden_lines(&self, app: &App) -> Option<Div> {
        let (text, tooltip) = self.hidden_text(app).zip(self.counts_tooltip(app))?;
        let button = ToolbarButton::without_icon(TOGGLE_IGNORE_TRIM_WHITESPACE, text, tooltip).keeping_focus();
        Some(div().debug_selector(|| "comparison-hidden-lines".to_owned()).flex_none().child(button))
    }

    /// Returns the upper line.
    pub(crate) fn render_upper_line(&self, theme: &Theme, app: &App) -> Div {
        let metrics = &theme.metrics;
        let button = |command: CommandId, icon: &'static str, tooltip: &'static str| ToolbarButton::new(command, icon, tooltip).keeping_focus();
        let mut changes = div().id("comparison-changes").debug_selector(|| "comparison-changes".to_owned()).flex_none();
        changes = changes.px(to_pixels(metrics.comparison_names_inset)).child(self.counts_text(app));
        if let Some(tooltip) = self.counts_tooltip(app) {
            changes = changes.tooltip(TooltipView::builder(tooltip));
        }
        // How wide the line is was seen when the texts below it were drawn.
        let has_room = |least: LogicalPixels| self.width().is_none_or(|width| width >= least.get());
        let hidden_lines = self.render_hidden_lines(app).filter(|_| has_room(metrics.comparison_least_width_with_hidden_count));
        let has_room_for_counts = has_room(metrics.comparison_least_width_with_line_counts);
        let line_counts = self.comparison(app).filter(|_| has_room_for_counts && !self.is_comparing()).map(|comparison| {
            let [removed, added] = [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.changed_line_count(side));
            let colors = &theme.colors;
            [
                line_count("comparison-removed-lines", (removed > 0).then(|| format!("-{removed}")), colors.comparison_removed_line, "Removed lines", theme),
                line_count("comparison-added-lines", (added > 0).then(|| format!("+{added}")), colors.comparison_added_line, "Added lines", theme),
            ]
        });
        let summary = button(TOGGLE_SUMMARY, SUMMARY_ICON, "Show Only What Differs (Ctrl+\\, Ctrl+5)")
            .with_text("Summary")
            .checked(self.shown_lines == ShownLines::Differing);
        let switches = div()
            .flex()
            .items_center()
            .min_w_0()
            .overflow_hidden()
            .child(button(TOGGLE_STAGING_CONTROLS, STAGING_CONTROLS_ICON, "Toggle staging controls visibility").with_text("Show Staging Controls"))
            .child(summary);
        div()
            .debug_selector(|| "comparison-upper-line".to_owned())
            .flex_none()
            .h(to_pixels(metrics.comparison_upper_line_height))
            .px(to_pixels(metrics.comparison_names_inset))
            .flex()
            .items_center()
            .overflow_hidden()
            .child(button(PREVIOUS_DIFFERENCE, PREVIOUS_DIFFERENCE_ICON, "Previous Difference (Shift+F8)"))
            .child(button(NEXT_DIFFERENCE, NEXT_DIFFERENCE_ICON, "Next Difference (F8)"))
            .child(changes)
            .children(line_counts.into_iter().flatten().flatten())
            .children(hidden_lines)
            .child(div().flex_1())
            .child(switches)
            .child(toolbar_separator(app))
            .child(
                button(SHOW_OPTIONS, "gear", "Comparison Options")
                    .with_drop_down_arrow_menu(comparison_options_menu(app))
                    .recording_bounds(Rc::clone(&self.options_menu.gear)),
            )
    }
}

/// Returns what stands in the place of a text that cannot be read for `reason`, with the way to read it again (COMPARE-063).
pub(crate) fn render_failure(reason: SharedString, theme: &Theme) -> AnyElement {
    let read_again = ToolbarButton::without_icon(READ_AGAIN, "Try Again", "Read This Text Again").keeping_focus();
    let shape = div().size_full().flex().flex_col().items_start().p(to_pixels(theme.metrics.comparison_names_inset));
    shape.child(div().max_w_full().child(reason)).child(read_again).into_any_element()
}

/// Returns the number of lines `text` on `ground`, or `None` without one. It has `tooltip`, and is called `selector` in tests.
fn line_count(selector: &'static str, text: Option<String>, ground: ThemeColor, tooltip: &'static str, theme: &Theme) -> Option<AnyElement> {
    let metrics = &theme.metrics;
    let shape = div().id(selector).debug_selector(move || selector.to_owned()).flex_none().flex().items_center();
    text.map(|shown| {
        shape
            .h(to_pixels(metrics.comparison_line_count_height))
            .px(to_pixels(metrics.comparison_line_count_inset))
            .mr(to_pixels(metrics.comparison_line_count_inset))
            .bg(to_color(ground))
            .child(shown)
            .tooltip(TooltipView::builder(tooltip))
            .into_any_element()
    })
}

/// Registers the command of the upper line whose stage is not built, which is red until then.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_upper_line(app: &mut App) -> Result<(), CommandError> {
    let command = Command::new(TOGGLE_STAGING_CONTROLS, "Show Staging Controls").with_icon(STAGING_CONTROLS_ICON);
    CommandDispatcher::register_placeholder(app, in_comparison(command))
}
