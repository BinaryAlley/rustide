//! "Snapshot Comparison" on the page of a session (MEMPROF-046).

use gpui::{AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, div, relative};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{ToolbarButton, ToolbarItem, command_tooltip, to_color, to_pixels, tool_window_toolbar};
use rustide_workspace::{MemorySnapshot, ObjectSums};
use serde_json::{Value, json};

use crate::{
    allocation_commands::SHOW_ALLOCATIONS,
    memory_analysis::MemoryAnalysis,
    numbers::share_of,
    size_label::sizes_label,
    snapshot_color::snapshot_color,
    snapshot_commands::{CLEAR_COMPARISON, COMPARE},
    snapshot_facts::SnapshotSizes,
};

/// What this part says while no snapshot is chosen.
const NONE_CHOSEN: &str = "Check the boxes of two snapshots to compare them.";

/// What it says with one.
const ONE_CHOSEN: &str = "Check the box of another snapshot to compare both.";

/// The two chosen snapshots with their bars, the older one first.
pub(crate) struct ChosenBars<'analysis> {
    /// Each snapshot with the pieces of its bar and their bytes.
    rows: [(&'analysis MemorySnapshot, Vec<(BarPiece, u64)>); 2],
    /// Why the bars show no more than the sizes, when they do not.
    line: Option<String>,
}

impl<'analysis> ChosenBars<'analysis> {
    /// Returns the bars for the snapshots that are chosen in `analysis`, or `None` before two are.
    pub(crate) fn of(analysis: &'analysis MemoryAnalysis) -> Option<Self> {
        let [older, newer] = analysis.chosen_pair()?;
        let bytes = [older, newer].map(|snapshot| SnapshotSizes::of(snapshot).map_or_default(|sizes| sizes.object_bytes));
        let sums = analysis.chosen_sums();
        let line = sums.as_ref().err().map(|reason| format!("The bars show the bytes of all objects. {reason}"));
        let [of_older, of_newer] = bar_pieces(bytes, sums.ok());
        Some(Self { rows: [(older, of_older), (newer, of_newer)], line })
    }

    /// Returns what a person sees of them as state (MEMPROF-141).
    pub(crate) fn state(&self) -> Value {
        let piece_state = |(piece, bytes): &(BarPiece, u64)| json!({ "label": piece.label(), "bytes": bytes });
        let bars = self.rows.each_ref().map(|(snapshot, pieces)| {
            let states: Vec<Value> = pieces.iter().map(piece_state).collect();
            json!({ "snapshot": snapshot.id().get(), "pieces": states })
        });
        json!({ "bars": bars, "line": self.line })
    }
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
pub(crate) fn bar_pieces(bytes: [u64; 2], sums: Option<ObjectSums>) -> [Vec<(BarPiece, u64)>; 2] {
    sums.map_or_else(
        || bytes.map(|size| vec![(BarPiece::Objects, size)]),
        |known| {
            let survived = (BarPiece::Survived, known.survived);
            [vec![survived, (BarPiece::Dead, known.dead)], vec![survived, (BarPiece::New, known.new)]]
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
    let line = |text: String| div().text_color(secondary).child(text);
    let Some(bars) = ChosenBars::of(analysis) else {
        return part.child(line(if analysis.chosen.is_empty() { NONE_CHOSEN } else { ONE_CHOSEN }.to_owned())).into_any_element();
    };
    let sum = |pieces: &[(BarPiece, u64)]| pieces.iter().fold(0_u64, |sum, (_, size)| sum.saturating_add(*size));
    let largest = bars.rows.iter().map(|(_, pieces)| sum(pieces)).max().unwrap_or_default();
    let rows = bars.rows.iter().map(|(snapshot, pieces)| render_row(snapshot, pieces, largest, theme));
    let button = |command: CommandId, icon_name: &'static str, text: &'static str| {
        ToolbarItem::Button(ToolbarButton::new(command, icon_name, command_tooltip(command, app)).with_text(text))
    };
    let [older, newer] = bars.rows.each_ref().map(|(snapshot, _)| snapshot.id().get().to_string());
    let times = CommandArguments::default().with("before", older).with("after", newer);
    let between = ToolbarButton::without_icon(SHOW_ALLOCATIONS, "Allocations Between", "Show what was allocated from the one snapshot to the other.");
    let mut buttons = vec![button(COMPARE, "compare", "Compare"), button(CLEAR_COMPARISON, "close", "Clear")];
    // Nobody knows when a snapshot of a file was taken in this session (MEMPROF-090).
    if bars.rows.iter().all(|(snapshot, _)| snapshot.session_time().is_some()) {
        buttons.push(ToolbarItem::Button(between.with_arguments(times)));
    }
    let buttons = tool_window_toolbar(buttons, app);
    let chosen = div().debug_selector(|| "memory-profiler-choice".to_owned()).flex().flex_col().gap(gap).children(rows);
    part.child(chosen).children(bars.line.map(line)).child(buttons).into_any_element()
}

/// Returns the row of `snapshot`, whose bar has `pieces` and is as long as its share of the `largest`.
fn render_row(snapshot: &MemorySnapshot, pieces: &[(BarPiece, u64)], largest: u64, theme: &Theme) -> AnyElement {
    let (colors, metrics) = (&theme.colors, &theme.metrics);
    let gap = to_pixels(metrics.list_cell_inset);
    let sizes = sizes_label(format!("memory-profiler-choice-{}-sizes", snapshot.id().get()), |write| {
        let texts: Vec<String> = pieces.iter().map(|(piece, bytes)| format!("{}: {}", piece.label(), write(*bytes))).collect();
        texts.join(", ")
    });
    let shapes = pieces.iter().map(|(piece, bytes)| div().h_full().w(relative(share_of(*bytes, largest))).bg(to_color(piece.color(colors))));
    let mark = div().flex_none().size(to_pixels(metrics.memory_profiler_mark_size)).bg(to_color(snapshot_color(snapshot.id(), colors)));
    let name = div().flex_none().w(relative(0.2)).truncate().child(snapshot.name().to_owned());
    let bar = div().flex_1().min_w_0().h(to_pixels(metrics.memory_profiler_comparison_height)).flex().children(shapes);
    let sizes = sizes.flex_none().text_color(to_color(colors.text_secondary));
    div().flex().items_center().gap(gap).child(mark).child(name).child(bar).child(sizes).into_any_element()
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_comparison.rs"]
mod tests;
