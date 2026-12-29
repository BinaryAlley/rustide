//! The trail at the left of a document (MEMPROF-060).

use gpui::{
    AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{ToolbarButton, ToolbarItem, command_tooltip, to_color, to_pixels, tool_window_toolbar};

use crate::{
    command_link::command_link,
    graph_commands::SHOW_SESSION,
    memory_analysis::MemoryAnalysis,
    numbers::size_text,
    profiled_session::ProfiledSession,
    profiler_commands::run_later,
    size_label::sizes_label,
    trail::BlockId,
    trail_block::{Subject, TrailBlock},
    view_commands::{BACK, FORWARD, OPEN_BLOCK, OPEN_RETAINED},
};

/// Returns the trail of `analysis`, whose session is `session`, with Back and Forward. Its first block leads to the page of the session (MEMPROF-017).
pub(crate) fn render_trail(analysis: &MemoryAnalysis, session: &ProfiledSession, theme: &Theme, app: &App) -> AnyElement {
    let present = analysis.trail.present_id();
    let button = |command, text: &'static str| ToolbarItem::Button(ToolbarButton::without_icon(command, text, command_tooltip(command, app)));
    let bar = tool_window_toolbar(vec![button(BACK, "Back"), button(FORWARD, "Forward")], app);
    let blocks = analysis.trail.shown().map(|(id, block)| render_block(analysis, (id, block), present, theme, app));
    let page = div().debug_selector(|| "memory-profiler-trail".to_owned()).size_full().flex().flex_col();
    let list = div()
        .id("memory-profiler-blocks")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(render_session_block(session, present.is_none(), theme))
        .children(blocks);
    page.child(bar).child(list).into_any_element()
}

/// Returns the first block, which stands for `session` and leads to its page. It is highlighted while that `is_shown`.
fn render_session_block(session: &ProfiledSession, is_shown: bool, theme: &Theme) -> AnyElement {
    let program = session.memory.program();
    div()
        .id("memory-profiler-block-session")
        .debug_selector(|| "memory-profiler-block-session".to_owned())
        .p(to_pixels(theme.metrics.list_cell_inset))
        .when(is_shown, |shown| shown.bg(to_color(theme.colors.unfocused_selection_fill)))
        .on_click(|_, _, click_app| run_later(SHOW_SESSION, CommandArguments::default(), click_app))
        .child(div().truncate().child(format!("{} ({})", program.name, program.process_id)))
        .into_any_element()
}

/// Returns the block `block` with the number `id`. The one with the number `present` is highlighted, and those below it are
/// dimmed, which are all on the page of the session.
fn render_block(analysis: &MemoryAnalysis, (id, block): (BlockId, &TrailBlock), present: Option<BlockId>, theme: &Theme, app: &App) -> AnyElement {
    let colors = &theme.colors;
    let gap = to_pixels(theme.metrics.list_cell_inset);
    let is_present = present == Some(id);
    // The blocks are numbered in the order in which they were opened, so that those below have larger numbers.
    let text_color = if present.is_none_or(|shown| id > shown) { colors.text_secondary } else { colors.text_primary };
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
        .children(block.size_line(size_text).map(|_| {
            let line = sizes_label(format!("memory-profiler-block-{id}-size"), |write| block.size_line(write).unwrap_or_default());
            line.truncate().text_color(to_color(colors.text_secondary))
        }))
        .children(retained)
        .into_any_element()
}
