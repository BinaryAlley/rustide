//! Where the arrow keys go from one tile of a snapshot to the next (MEMPROF-019).

use gpui::{Bounds, Pixels};

/// Returns the place of the tile below the one at `place` when `is_down`, or else of the one above it: in the nearest row, the one that is nearest to it from
/// left to right. There is none before the first row and behind the last.
pub(crate) fn tile_beside(tiles: &[Bounds<Pixels>], place: usize, is_down: bool) -> Option<usize> {
    let present = tiles.get(place)?;
    let is_beside = |tile: &Bounds<Pixels>| if is_down { tile.top() >= present.bottom() } else { tile.bottom() <= present.top() };
    let distance = |tile: &Bounds<Pixels>| ((tile.top() - present.top()).abs(), (tile.left() - present.left()).abs());
    tiles.iter().enumerate().filter(|(_, tile)| is_beside(tile)).min_by_key(|(_, tile)| distance(tile)).map(|(found, _)| found)
}

#[cfg(test)]
#[path = "../tests/unit/tile_places.rs"]
mod tests;
