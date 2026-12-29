//! "Snapshot Comparison" on the page of a session (MEMPROF-046).

use gpui::{AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, div, relative};
use rustide_commands::CommandId;
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{ToolbarButton, ToolbarItem, command_tooltip, group_digits, to_color, to_pixels, tool_window_toolbar};
use rustide_workspace::MemorySnapshot;

use crate::{
    memory_analysis::MemoryAnalysis,
    numbers::share_of,
    snapshot_color::snapshot_color,
    snapshot_commands::{CLEAR_COMPARISON, COMPARE},
    snapshot_facts::SnapshotSizes,
};

/// What this part says while no snapshot is chosen.
const NONE_CHOSEN: &str = "Check the boxes of two snapshots to compare them.";

/// What it says with one.
const ONE_CHOSEN: &str = "Check the box of another snapshot to compare both.";

/// Why the bars show no more than the sizes.
const NOT_FOLLOWED: &str =
    "The bars show the bytes of the objects. Which of them survived is not known, because Rustide does not follow objects from one snapshot to the next yet.";

/// How many bytes of the objects of two snapshots are in both or only in one of them. Whoever follows the objects works them out (MEMPROF-043).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SurvivalSizes {
    /// The bytes of the objects in both.
    pub(crate) survived: u64,
    /// The bytes of those that only the newer one has.
    pub(crate) new: u64,
    /// The bytes of those that only the older one has.
    pub(crate) dead: u64,
}

/// What a piece of a bar stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarPiece {
    /// All objects, while it is not known which of them survived.
    Objects,
    /// The objects in both snapshots.
    Survived,
    /// Those that only the newer one has.
    New,
    /// Those that only the older one has.
    Dead,
}

impl BarPiece {
    /// Returns what a person reads of it.
    const fn label(self) -> &'static str {
        match self {
            Self::Objects => "Objects",
            Self::Survived => "Survived",
            Self::New => "New",
            Self::Dead => "Dead",
        }
    }

    /// Returns its color.
    const fn color(self, colors: &ThemeColors) -> ThemeColor {
        let [survived, new, dead] = colors.memory_profiler_survival;
        match self {
            Self::Objects | Self::Survived => survived,
            Self::New => new,
            Self::Dead => dead,
        }
    }
}

/// Returns the pieces of the bars of the older and the newer snapshot, whose objects have `bytes`.
pub(crate) fn bar_pieces(bytes: [u64; 2], survival: Option<SurvivalSizes>) -> [Vec<(BarPiece, u64)>; 2] {
    survival.map_or_else(
        || bytes.map(|size| vec![(BarPiece::Objects, size)]),
        |sizes| {
            let survived = (BarPiece::Survived, sizes.survived);
            [vec![survived, (BarPiece::Dead, sizes.dead)], vec![survived, (BarPiece::New, sizes.new)]]
        },
    )
}

/// Returns the part of the page with the chosen snapshots of `analysis`.
pub(crate) fn render_comparison(analysis: &MemoryAnalysis, theme: &Theme, app: &App) -> AnyElement {
    let gap = to_pixels(theme.metrics.list_cell_inset);
    let secondary = to_color(theme.colors.text_secondary);
    let part = div()
        .debug_selector(|| "memory-profiler-comparison".to_owned())
        .flex_none()
        .flex()
        .flex_col()
        .gap(gap)
        .p(gap)
        .border_t_1()
        .border_color(to_color(theme.colors.pane_border))
        .child("Snapshot Comparison");
    let line = |text: &'static str| div().text_color(secondary).child(text);
    let Some(pair) = analysis.chosen_pair() else {
        return part.child(line(if analysis.chosen.is_empty() { NONE_CHOSEN } else { ONE_CHOSEN })).into_any_element();
    };
    let bytes = pair.map(|snapshot| SnapshotSizes::of(snapshot).map_or_default(|sizes| sizes.object_bytes));
    let bars = bar_pieces(bytes, analysis.survival);
    let sum = |pieces: &[(BarPiece, u64)]| pieces.iter().fold(0_u64, |sum, (_, size)| sum.saturating_add(*size));
    let largest = bars.iter().map(|pieces| sum(pieces)).max().unwrap_or_default();
    let rows = pair.into_iter().zip(&bars).map(|(snapshot, pieces)| render_row(snapshot, pieces, largest, theme));
    let button = |command: CommandId, icon_name: &'static str, text: &'static str| {
        ToolbarItem::Button(ToolbarButton::new(command, icon_name, command_tooltip(command, app)).with_text(text))
    };
    let buttons = tool_window_toolbar(vec![button(COMPARE, "compare", "Compare"), button(CLEAR_COMPARISON, "close", "Clear")], app);
    let chosen = div().debug_selector(|| "memory-profiler-choice".to_owned()).flex().flex_col().gap(gap).children(rows);
    part.child(chosen).children(analysis.survival.is_none().then(|| line(NOT_FOLLOWED))).child(buttons).into_any_element()
}

/// Returns the row of `snapshot`, whose bar has `pieces` and is as long as its share of the `largest`.
fn render_row(snapshot: &MemorySnapshot, pieces: &[(BarPiece, u64)], largest: u64, theme: &Theme) -> AnyElement {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let gap = to_pixels(metrics.list_cell_inset);
    let texts: Vec<String> = pieces.iter().map(|(piece, bytes)| format!("{}: {} bytes", piece.label(), group_digits(&bytes.to_string()))).collect();
    let shapes = pieces.iter().map(|(piece, bytes)| div().h_full().w(relative(share_of(*bytes, largest))).bg(to_color(piece.color(colors))));
    let mark = div().flex_none().size(to_pixels(metrics.memory_profiler_mark_size)).bg(to_color(snapshot_color(snapshot.id(), colors)));
    let name = div().flex_none().w(relative(0.2)).truncate().child(snapshot.name().to_owned());
    let bar = div().flex_1().min_w_0().h(to_pixels(metrics.memory_profiler_comparison_height)).flex().children(shapes);
    let sizes = div().flex_none().text_color(to_color(colors.text_secondary)).child(texts.join(", "));
    div().flex().items_center().gap(gap).child(mark).child(name).child(bar).child(sizes).into_any_element()
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_comparison.rs"]
mod tests;
