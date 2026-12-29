//! The color that a snapshot has in its tile, in the graph and in the comparison (MEMPROF-019).

use rustide_theme::{ThemeColor, ThemeColors};
use rustide_workspace::MemorySnapshotId;

/// Returns which of the eight colors the snapshot `id` has, counted from 0. A session gives each number once, so that neighbors never share a color.
pub(crate) const fn color_number(id: MemorySnapshotId) -> u64 {
    id.get().saturating_sub(1) % 8
}

/// Returns the color of the snapshot `id`.
pub(crate) const fn snapshot_color(id: MemorySnapshotId, colors: &ThemeColors) -> ThemeColor {
    let [first, second, third, fourth, fifth, sixth, seventh, eighth] = colors.memory_profiler_snapshots;
    match color_number(id) {
        0 => first,
        1 => second,
        2 => third,
        3 => fourth,
        4 => fifth,
        5 => sixth,
        6 => seventh,
        _ => eighth,
    }
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_color.rs"]
mod tests;
