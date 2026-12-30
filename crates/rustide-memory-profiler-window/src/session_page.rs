//! The [`SessionPage`] type.

use gpui::{
    AppContext as _, Context, Div, Entity, FocusHandle, Focusable, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ToolbarButton, ToolbarItem, check_box, command_tooltip, group_digits, minutes_text, to_color, to_pixels, tool_window_toolbar,
};
use rustide_workspace::AllocationStatus;

use crate::{
    allocation_commands::{RECORD_ALLOCATIONS, STOP_RECORDING_ALLOCATIONS},
    command_link::command_link,
    graph_area::{GraphArea, stretch_arguments},
    graph_commands::{FOLLOW_GRAPH, SHOW_STRETCH, SHOW_WHOLE_TIME, TOGGLE_UNMANAGED_MEMORY},
    memory_analysis::MemoryAnalysis,
    memory_graph::MemoryGraph,
    profiled_session::sentence,
    profiler_commands::run_later,
    scrolled_page::ScrolledPage,
    snapshot_comparison::render_comparison,
    snapshot_list::SnapshotList,
};

/// How many findings the line above the graph has. They are the latest.
const SHOWN_FINDINGS: usize = 3;

/// What the line below the graph says before anything was recorded (MEMPROF-090).
pub(crate) const NOT_RECORDED: &str = "Recorded allocations show which code allocates. A program that allocates all the time can take twice as long meanwhile.";

/// The page of a session, with which the document begins and to which the first block of the trail leads back: the graph of the memory, the snapshots and
/// their comparison (MEMPROF-017). What it shows belongs to the [`MemoryAnalysis`].
pub(crate) struct SessionPage {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// The memory over the time.
    graph: Entity<GraphArea>,
    /// The tiles of the snapshots.
    snapshots: Entity<SnapshotList>,
    /// How far the page is scrolled.
    page: ScrolledPage,
    /// The subscription that draws the page again when the analysis changes.
    _observation: Subscription,
}

impl SessionPage {
    /// Creates the page of the session of `analysis`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let observation = context.observe(analysis, |_, _, observer_context| observer_context.notify());
        let graph = context.new(|graph_context| GraphArea::new(analysis, graph_context));
        let page = ScrolledPage::default();
        let snapshots = context.new(|list_context| SnapshotList::new(analysis, page.scroll(), list_context));
        Self { analysis: analysis.clone(), graph, snapshots, page, _observation: observation }
    }

    /// Selects a tile because the page gets the keyboard, unless one is selected (MEMPROF-049).
    pub(crate) fn select_any(&self, context: &mut Context<'_, Self>) {
        self.snapshots.update(context, |list, list_context| list.select_any(list_context));
    }

    /// Returns the line with what was found, each a link to its stretch (MEMPROF-027), and with Follow and Show Whole Time (MEMPROF-018).
    fn render_findings(graph: &MemoryGraph, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let gap = to_pixels(theme.metrics.list_cell_inset);
        let found = graph.timeline().findings().found();
        let hidden = found.len().saturating_sub(SHOWN_FINDINGS);
        let links = found.iter().enumerate().skip(hidden).map(|(place, finding)| {
            let text = format!("{} ({})", finding.kind.text(), minutes_text(finding.span.start().whole_milliseconds()));
            command_link(SHOW_STRETCH, &format!("finding-{place}"), &text, stretch_arguments(finding.span), theme, context)
        });
        let more = (hidden > 0).then(|| div().flex_none().text_color(to_color(theme.colors.text_secondary)).child(format!("{hidden} earlier")));
        let row = div().debug_selector(|| "memory-profiler-findings".to_owned()).flex_none().flex().gap(gap).px(gap);
        let link = |command, text| command_link(command, "link", text, CommandArguments::default(), theme, context);
        let follow = (graph.is_running() && !graph.view().is_following()).then(|| link(FOLLOW_GRAPH, "Follow"));
        let whole = (!graph.view().is_whole()).then(|| link(SHOW_WHOLE_TIME, "Show Whole Time"));
        row.child(div().flex_1().min_w_0().flex().gap(gap).children(more).children(links)).children(follow).children(whole)
    }

    /// Returns the button that records the allocations or ends that, with how the recording goes (MEMPROF-090, MEMPROF-097).
    fn render_recording(status: &AllocationStatus, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let gap = to_pixels(theme.metrics.list_cell_inset);
        let command = if status.is_recording { STOP_RECORDING_ALLOCATIONS } else { RECORD_ALLOCATIONS };
        let button = ToolbarButton::without_icon(command, "Record Allocations", command_tooltip(command, context)).checked(status.is_recording);
        let text = div().debug_selector(|| "memory-profiler-recording".to_owned()).flex_1().min_w_0().text_color(to_color(theme.colors.text_secondary));
        let row = div().flex_none().flex().items_center().gap(gap).px(gap);
        row.child(div().flex_none().child(tool_window_toolbar(vec![ToolbarItem::Button(button)], context))).child(text.child(recording_text(status)))
    }

    /// Returns the heading of the snapshots with the box for what is not managed, while there is a graph (MEMPROF-022).
    fn render_heading(graph: Option<&MemoryGraph>, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let gap = to_pixels(metrics.list_cell_inset);
        let choice = graph.map(|shown| {
            let group = SharedString::new_static("memory-profiler-unmanaged");
            let mark = check_box(shown.shows_unmanaged(), group.clone(), (metrics.check_box_width, metrics.check_box_height), window, context);
            let toggled = div().id(group.clone()).group(group).debug_selector(|| "memory-profiler-unmanaged".to_owned()).flex().items_center().gap(gap);
            toggled
                .on_click(|_, _, click_app| run_later(TOGGLE_UNMANAGED_MEMORY, CommandArguments::default(), click_app))
                .child(mark)
                .child("Show Unmanaged Memory")
        });
        let title = div().flex_1().min_w_0().font_weight(FontWeight::BOLD).child("Memory Snapshots");
        let row = div().flex_none().flex().items_center().p(gap).border_t_1().border_color(to_color(theme.colors.pane_border));
        row.child(title).children(choice)
    }
}

/// Returns what a person reads of the recording `status` (MEMPROF-097).
pub(crate) fn recording_text(status: &AllocationStatus) -> String {
    if status.stretches.is_empty() && status.problem.is_none() {
        return NOT_RECORDED.to_owned();
    }
    let samples = format!("{} samples.", group_digits(&status.sample_count.to_string()));
    let state = if status.is_recording { "Recording: " } else { "Not recording: " };
    let limit = status.limit.map(|limit| sentence(&limit));
    let others = [limit, status.problem.as_ref().map(sentence), missing_text(status.lost_count), status.names_problem.as_ref().map(sentence)];
    others.into_iter().flatten().fold(format!("{state}{samples}"), |text, other| format!("{text} {other}"))
}

/// Returns what has to be said of `count` missing events, if there are any (MEMPROF-097).
pub(crate) fn missing_text(count: u64) -> Option<String> {
    (count > 0).then(|| format!("At least {} events are missing, so the numbers are too low.", group_digits(&count.to_string())))
}

impl Focusable for SessionPage {
    fn focus_handle(&self, app: &gpui::App) -> FocusHandle {
        self.snapshots.focus_handle(app)
    }
}

impl Render for SessionPage {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let analysis = self.analysis.read(context);
        let gap = to_pixels(theme.metrics.list_cell_inset);
        let secondary = to_color(theme.colors.text_secondary);
        let messages = [analysis.request_problem(), analysis.graph_message()].into_iter().flatten();
        let messages = messages.map(|text| div().debug_selector(|| "memory-profiler-message".to_owned()).flex_none().px(gap).text_color(secondary).child(text));
        let graph = analysis.graph().ok();
        let findings = graph.map(|shown| Self::render_findings(shown, &theme, context));
        let area = graph.map(|_| div().flex_none().child(self.graph.clone()));
        let recording = analysis.recording().map(|status| Self::render_recording(&status, &theme, context));
        // Every part keeps its height, and what has no room is reached by scrolling the page (MEMPROF-009).
        let body = div()
            .flex()
            .flex_col()
            .children(messages)
            .children(findings)
            .children(area)
            .children(recording)
            .child(Self::render_heading(graph, &theme, window, context))
            .child(div().flex_none().child(self.snapshots.clone()))
            .child(render_comparison(analysis, &theme, context));
        self.page.render("memory-profiler-page", body, |this: &mut Self| &mut this.page, &theme, context)
    }
}

#[cfg(test)]
#[path = "../tests/unit/session_page.rs"]
mod tests;
