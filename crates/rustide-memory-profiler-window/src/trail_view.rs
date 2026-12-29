//! The trail at the left of a document (MEMPROF-060).

use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, relative,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{ToolbarButton, ToolbarItem, command_tooltip, to_color, to_pixels, tool_window_toolbar};

use crate::{
    command_link::command_link,
    memory_analysis::MemoryAnalysis,
    profiler_commands::run_later,
    trail::BlockId,
    trail_block::{Subject, TrailBlock},
    view_commands::{BACK, FORWARD, OPEN_BLOCK, OPEN_RETAINED},
};

/// The part of the height of the left area that the trail has at most. Behind that it scrolls.
const MOST_HEIGHT: f32 = 0.5;

/// Returns the trail of `analysis` with Back and Forward, or `None` before anything was opened.
pub(crate) fn render_trail(analysis: &MemoryAnalysis, theme: &Theme, app: &App) -> Option<AnyElement> {
    let present = analysis.trail.present_id()?;
    let button = |command, text: &'static str| ToolbarItem::Button(ToolbarButton::without_icon(command, text, command_tooltip(command, app)));
    let bar = tool_window_toolbar(vec![button(BACK, "Back"), button(FORWARD, "Forward")], app);
    let blocks = analysis.trail.shown().map(|(id, block)| render_block(analysis, (id, block), present, theme, app));
    let page = div().debug_selector(|| "memory-profiler-trail".to_owned()).flex_none().max_h(relative(MOST_HEIGHT)).flex().flex_col();
    let list = div().id("memory-profiler-blocks").flex_1().min_h_0().overflow_y_scroll().children(blocks);
    Some(page.border_t_1().border_color(to_color(theme.colors.pane_border)).child(bar).child(list).into_any_element())
}

/// Returns the block `block` with the number `id`. The one with the number `present` is highlighted, and those below it are dimmed.
fn render_block(analysis: &MemoryAnalysis, (id, block): (BlockId, &TrailBlock), present: BlockId, theme: &Theme, app: &App) -> AnyElement {
    let colors = &theme.colors;
    let gap = to_pixels(theme.metrics.list_cell_inset);
    let is_present = id == present;
    // The blocks are numbered in the order in which they were opened, so that those below have larger numbers.
    let text_color = if id > present { colors.text_secondary } else { colors.text_primary };
    let has_retained = is_present && !block.subject.is_snapshot() && !matches!(block.subject, Subject::Comparison(_));
    let retained =
        has_retained.then(|| div().flex().child(command_link(OPEN_RETAINED, "present", "Open What It Retains", CommandArguments::default(), theme, app)));
    div()
        .id(("memory-profiler-block", id))
        .debug_selector(move || format!("memory-profiler-block-{id}"))
        .flex()
        .flex_col()
        .p(gap)
        .text_color(to_color(text_color))
        .when(is_present, |shown| shown.bg(to_color(colors.unfocused_selection_fill)))
        .on_click(move |_, _, click_app| run_later(OPEN_BLOCK, CommandArguments::default().with("block", id.to_string()), click_app))
        .child(div().truncate().child(analysis.block_name(block)))
        .children(block.size_text().map(|text| div().truncate().text_color(to_color(colors.text_secondary)).child(text)))
        .children(retained)
        .into_any_element()
}
