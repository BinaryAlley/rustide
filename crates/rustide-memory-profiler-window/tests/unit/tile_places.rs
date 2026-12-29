//! Unit tests for the way from one tile to the next.

use gpui::{Bounds, Pixels, point, px, size};

use crate::tile_places::tile_beside;

/// Returns the bounds of tiles in rows of three, five in all.
fn tiles() -> Vec<Bounds<Pixels>> {
    let corners = [(0.0, 0.0), (110.0, 0.0), (220.0, 0.0), (0.0, 60.0), (110.0, 60.0)];
    corners.map(|(x, y)| Bounds::new(point(px(x), px(y)), size(px(100.0), px(50.0)))).to_vec()
}

/// Covers MEMPROF-019: Up and Down stay in the column, or go to the nearest tile of a shorter row.
#[test]
fn tile_beside_when_there_is_another_row_should_go_to_the_nearest_tile_in_it() {
    let found = [(0, true), (1, true), (2, true), (3, false), (4, false)].map(|(place, is_down)| tile_beside(&tiles(), place, is_down));
    assert_eq!(found, [Some(3), Some(4), Some(4), Some(0), Some(1)]);
}

/// Covers MEMPROF-019: there is nothing above the first row and below the last.
#[test]
fn tile_beside_when_there_is_no_other_row_should_find_none() {
    assert_eq!([tile_beside(&tiles(), 1, false), tile_beside(&tiles(), 3, true), tile_beside(&tiles(), 9, true)], [None; 3]);
}
