//! The [`TestCounter`] type.

use gpui::{
    App, Div, ElementId, InteractiveElement as _, IntoElement as _, ParentElement as _, Stateful, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, ToolbarControl, ToolbarItem, TooltipView, icon, to_color};
use serde_json::{Value, json};

use crate::{TestState, test_commands::FILTER_BY_STATE, test_rows::TestRows};

/// One counter of the Test Explorer's toolbar: how many tests there are, or how many of them are in one state (TESTEXP-040).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TestCounter {
    /// The state whose tests it counts, or `None` for all tests.
    pub(crate) state: Option<TestState>,
    /// The number.
    pub(crate) count: usize,
}

impl TestCounter {
    /// Returns the counters of `rows`, left to right: all tests, the passed and the failed ones always, the skipped ones and those that did not run only while
    /// there are any.
    pub(crate) fn all(rows: &TestRows) -> Vec<Self> {
        let of = |state: TestState| Self { state: Some(state), count: rows.count(state) };
        let mut counters = vec![Self { state: None, count: rows.test_count() }, of(TestState::Passed), of(TestState::Failed)];
        counters.extend([of(TestState::Skipped), of(TestState::NotRun)].into_iter().filter(|counter| counter.count > 0));
        counters
    }

    /// Returns the name of the counter in the window's state.
    pub(crate) const fn name(self) -> &'static str {
        match self.state {
            None => "all",
            Some(state) => state.name(),
        }
    }

    /// Returns the icon before the number.
    const fn icon(self) -> &'static str {
        match self.state {
            None => "test-explorer",
            Some(state) => state.icon(false),
        }
    }

    /// Returns the tooltip: the number and what it counts.
    pub(crate) fn tooltip(self) -> String {
        let word = if self.count == 1 { "test" } else { "tests" };
        match self.state {
            None => format!("{} {word}", self.count),
            Some(state) => format!("{} {} {word}", self.count, state.label().to_lowercase()),
        }
    }

    /// Returns the counter as the window's state lists it: its name, its number, the number as it is written, without separators, and its tooltip.
    pub(crate) fn state(self) -> Value {
        json!({ "name": self.name(), "count": self.count, "text": self.count.to_string(), "tooltip": self.tooltip() })
    }

    /// Returns the counter as it stands in the toolbar: a frame as wide as its glyph and its number need. A click runs its command, and while that is not
    /// implemented the counter is marked as a toolbar button is: with the wash over the glyph and the number in the red (NOTDONE-003).
    fn render(self, theme: &Theme, window: &Window, app: &App) -> Stateful<Div> {
        let name = self.name();
        let is_marked = !CommandDispatcher::is_implemented(app, FILTER_BY_STATE);
        let wash = is_marked.then(|| div().absolute().inset_0().bg(to_color(theme.colors.not_implemented_icon_wash)));
        let number_color = if is_marked { theme.colors.not_implemented_text } else { theme.colors.text_secondary };
        div()
            .id(ElementId::Name(format!("test-counter-{name}").into()))
            .debug_selector(move || format!("test-counter-{name}"))
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .h(px(theme.metrics.toolbar_button_width.get()))
            .pl(px(theme.metrics.toolbar_text_button_start.get()))
            .pr(px(theme.metrics.toolbar_text_button_end.get()))
            .border_1()
            .border_color(to_color(theme.colors.accent))
            .child(div().relative().flex_none().child(icon(self.icon(), window)).children(wash))
            .child(
                div().pl(px(theme.metrics.toolbar_text_button_gap.get())).whitespace_nowrap().text_color(to_color(number_color)).child(self.count.to_string()),
            )
            .on_click(|_, _, click_app| {
                let outcome = CommandDispatcher::run(FILTER_BY_STATE, &CommandArguments::default(), click_app);
                tracing::debug!(?outcome, "a counter of the Test Explorer clicked");
            })
            .tooltip(TooltipView::builder(self.tooltip()))
    }

    /// Returns `counters` as they stand in the toolbar, side by side without a gap.
    fn render_all(counters: &[Self], theme: &Theme, window: &Window, app: &App) -> Div {
        div().flex().flex_row().flex_none().items_center().children(counters.iter().map(|counter| counter.render(theme, window, app)))
    }

    /// Returns `counters` as one control of the toolbar, which are left out together where there is no room (SETOOL-022).
    pub(crate) fn control(counters: Vec<Self>) -> ToolbarItem {
        ToolbarItem::Control(ToolbarControl::new(FILTER_BY_STATE, "counters", move |window, app| {
            Self::render_all(&counters, &ActiveTheme::of(app), window, app).into_any_element()
        }))
    }
}

#[cfg(test)]
#[path = "../tests/unit/test_counter.rs"]
mod tests;
