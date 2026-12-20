//! Drawing one line of a version beside the same row of the other version (FILECMD-043).

use gpui::{
    AnyElement, Font, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, SharedString, Styled as _, StyledText, div,
    prelude::FluentBuilder as _, px,
};
use rustide_text::ComparedRow;
use rustide_theme::Theme;

use crate::{comparison_line::ComparisonLine, comparison_selection::ComparisonSelection, open_comparison::ComparisonSide, to_color};

/// What every row of a comparison is drawn with.
#[derive(Debug, Clone)]
pub(crate) struct ComparisonRowStyle {
    /// The theme.
    pub(crate) theme: Theme,
    /// The editor's font.
    pub(crate) font: Font,
    /// How wide each row is, so that all of them scroll equally far.
    pub(crate) width: Pixels,
    /// How far from where the rows begin the edge is that the signs stay at, however far the text is scrolled.
    pub(crate) sign_left: Pixels,
    /// What is marked on this side.
    pub(crate) selection: Option<ComparisonSelection>,
}

/// Returns how much room there is at the left edge for the sign of a line that differs.
pub(crate) fn sign_width(theme: &Theme) -> Pixels {
    px(theme.metrics.comparison_sign_width.get())
}

/// Returns the row `index` as `side` shows it: `line`, or a gap when that side has none. A line that differs has the color of its side, and a sign at the edge.
pub(crate) fn render_comparison_row(side: ComparisonSide, index: usize, row: &ComparedRow, line: Option<&str>, style: &ComparisonRowStyle) -> AnyElement {
    let (colors, name) = (&style.theme.colors, side.name());
    let (changed_fill, sign) = match side {
        ComparisonSide::Left => (colors.comparison_removed_fill, "\u{2212}"),
        ComparisonSide::Right => (colors.comparison_added_fill, "+"),
    };
    let fill = if line.is_none() { Some(colors.comparison_gap_fill) } else { (!row.is_equal).then_some(changed_fill) };
    let sign = (line.is_some() && !row.is_equal).then(|| {
        div()
            .debug_selector(move || format!("comparison-{name}-sign-{index}"))
            .absolute()
            .left(style.sign_left)
            .w(sign_width(&style.theme))
            .h_full()
            .flex()
            .justify_center()
            .bg(to_color(changed_fill))
            .child(sign)
    });
    div()
        .debug_selector(move || format!("comparison-{name}-row-{index}"))
        .relative()
        .h(px(style.theme.metrics.editor_line_height.get()))
        .min_w(style.width)
        .w_full()
        .pl(sign_width(&style.theme))
        .flex()
        .whitespace_nowrap()
        .when_some(fill, |element, color| element.bg(to_color(color)))
        .children(line.map(|text| render_text(text, name, index, style)))
        .children(sign)
        .into_any_element()
}

/// Returns the text `line` of the row `index` with what is marked of it.
fn render_text(line: &str, name: &'static str, index: usize, style: &ComparisonRowStyle) -> AnyElement {
    let shown = ComparisonLine::new(line);
    let fill = to_color(style.theme.colors.selection_fill);
    let marked = style.selection.and_then(|found| found.range_in(index, line.len()));
    let highlights = marked
        .iter()
        .map(|(range, _)| (shown.drawn_range(range), HighlightStyle { background_color: Some(fill), ..HighlightStyle::default() }))
        .filter(|(range, _)| !range.is_empty())
        .collect::<Vec<_>>();
    // The mark on a line break shows that an empty line is marked too.
    let line_break = marked.filter(|(_, has_line_break)| *has_line_break).map(|_| div().w(sign_width(&style.theme)).h_full().bg(fill));
    let text = StyledText::new(SharedString::from(shown.text)).with_highlights(highlights);
    div()
        .h_full()
        .flex()
        .child(div().debug_selector(move || format!("comparison-{name}-text-{index}")).flex_none().child(text))
        .children(line_break)
        .into_any_element()
}
