//! How far the view scrolls so that a place in the text can be seen: no further than it takes, and not under a box that covers a corner (QUICKFIND-007).

/// The rows or columns from a first one to before a last one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Span {
    /// Where they begin.
    pub(crate) start: f32,
    /// Where they end.
    pub(crate) end: f32,
}

/// The upper right corner of the view, where a box lies over the text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CoveredCorner {
    /// How many rows it covers from the top, parts of one too.
    pub(crate) rows: f32,
    /// How many columns at the left it leaves free, which is less than nothing in a view that is narrower than the box.
    pub(crate) free_columns: f32,
}

/// Returns the first row or column of the view that shows `wanted`, when it begins with `first` now and shows `shown_count` of them. What is longer than the
/// view is shown from its start.
pub(crate) const fn first_to_show(wanted: Span, first: f32, shown_count: f32) -> f32 {
    if wanted.start < first {
        wanted.start
    } else if wanted.end > first + shown_count {
        (wanted.end - shown_count).min(wanted.start)
    } else {
        first
    }
}

/// Returns the first row and column of the view that shows `rows` and `columns` beside `corner`, when it begins with `first` now, where it shows them but for
/// the box, and is `shown_rows` high. It scrolls up, and only right at the start of the text, where that is not possible, to the right. What fits nowhere
/// beside the box stays where it is.
pub(crate) fn first_beside_corner(rows: Span, columns: Span, first: (f32, f32), shown_rows: f32, corner: CoveredCorner) -> (f32, f32) {
    let (top, left) = first;
    let is_covered = rows.start - top < corner.rows && columns.end - left > corner.free_columns;
    if !is_covered {
        return first;
    }
    // Whole rows, so that a view that begins with a whole row still does.
    let higher = rows.start - corner.rows.ceil();
    if higher >= 0.0 && rows.end - higher <= shown_rows {
        return (higher, left);
    }
    let further_right = columns.end - corner.free_columns.floor();
    if further_right <= columns.start { (top, further_right) } else { first }
}

#[cfg(test)]
#[path = "../tests/unit/view_scroll.rs"]
mod tests;
