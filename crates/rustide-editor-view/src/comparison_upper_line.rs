//! The line at the top of a comparison: the arrows, the counts and the options (COMPARE-020 to COMPARE-024).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use rustide_commands::CommandId;
use rustide_text::ComparedSide;
use rustide_theme::{LogicalPixels, Theme, ThemeColor};
use rustide_user_interface::{ToolbarButton, TooltipView, to_color, to_pixels, toolbar_separator};

use crate::{
    ComparisonDocument,
    comparison_modes::{SHOW_OPTIONS, comparison_options_menu},
    comparison_moving::{NEXT_DIFFERENCE, NEXT_DIFFERENCE_ICON, PREVIOUS_DIFFERENCE, PREVIOUS_DIFFERENCE_ICON, READ_AGAIN},
    comparison_options::{STAGING_CONTROLS_ICON, TOGGLE_IGNORE_TRIM_WHITESPACE, TOGGLE_STAGING_CONTROLS},
    comparison_summary::{SUMMARY_ICON, ShownLines, TOGGLE_SUMMARY},
    whole_versions::COMPARING,
};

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

    /// Returns whether the buttons have their texts, which are the first to go when it gets narrow (COMPARE-022).
    fn has_button_texts(&self, theme: &Theme) -> bool {
        let is_staging = !self.offered_actions().is_empty() || !self.file_actions.offered.is_empty();
        let metrics = &theme.metrics;
        let least = if is_staging { metrics.comparison_least_width_with_staging_texts } else { metrics.comparison_least_width_with_summary_text };
        self.has_room(least)
    }

    /// Returns whether the line is at least as wide as `least`. How wide it is was seen when the texts below it were drawn.
    fn has_room(&self, least: LogicalPixels) -> bool {
        self.width().is_none_or(|width| width >= least.get())
    }

    /// Returns the buttons for the whole file, such as "Stage All" (COMPARE-020).
    fn render_file_actions(&self, theme: &Theme, app: &App) -> Vec<ToolbarButton> {
        let path = self.document().read(app).file_path().to_string_lossy();
        let has_texts = self.has_button_texts(theme);
        let buttons = self.shown_file_actions().iter().map(|action| {
            let button = action.button(&path).available_when(self.file_actions.can_run);
            if has_texts { button.with_text(action.text) } else { button }
        });
        buttons.collect()
    }

    /// Returns the buttons at the right that are on or off: "Show Staging Controls", unless nothing can be staged, and "Summary".
    fn render_switches(&self, theme: &Theme) -> Div {
        let has_texts = self.has_button_texts(theme);
        let switch = |(command, icon, tooltip): (CommandId, &'static str, &'static str), text: &'static str, is_on: bool| {
            let button = ToolbarButton::new(command, icon, tooltip).keeping_focus().checked(is_on);
            if has_texts { button.with_text(text) } else { button }
        };
        let staging = (!self.offered_actions().is_empty()).then(|| {
            let toggle = (TOGGLE_STAGING_CONTROLS, STAGING_CONTROLS_ICON, "Toggle staging controls visibility");
            switch(toggle, "Show Staging Controls", self.options.shows_staging_controls)
        });
        let toggle = (TOGGLE_SUMMARY, SUMMARY_ICON, "Show Only What Differs (Ctrl+\\, Ctrl+5)");
        let summary = switch(toggle, "Summary", self.shown_lines == ShownLines::Differing);
        div().flex().items_center().min_w_0().overflow_hidden().children(staging).child(summary)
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
        let hidden_lines = self.render_hidden_lines(app).filter(|_| self.has_room(metrics.comparison_least_width_with_hidden_count));
        let has_room_for_counts = self.has_room(metrics.comparison_least_width_with_line_counts);
        let line_counts = self.comparison(app).filter(|_| has_room_for_counts && !self.is_comparing()).map(|comparison| {
            let [removed, added] = [ComparedSide::Left, ComparedSide::Right].map(|side| comparison.changed_line_count(side));
            let colors = &theme.colors;
            [
                line_count("comparison-removed-lines", (removed > 0).then(|| format!("-{removed}")), colors.comparison_removed_line, "Removed lines", theme),
                line_count("comparison-added-lines", (added > 0).then(|| format!("+{added}")), colors.comparison_added_line, "Added lines", theme),
            ]
        });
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
            .children(self.render_file_actions(theme, app))
            .children(self.render_line_actions(app))
            .child(div().flex_1())
            .child(self.render_switches(theme))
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
