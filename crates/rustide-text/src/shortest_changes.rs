//! Finding what two sequences have in common, with the fewest changes that make one into the other.
//!
//! This is the greedy algorithm of Eugene W. Myers, "An O(ND) Difference Algorithm and Its Variations" (1986): after each further change it keeps, for every
//! distance between the places in both sequences, the furthest place that can be reached. Equal elements cost nothing. Its time grows with the square of the
//! number of changes, so after [`MOST_CHANGES`] the best place so far is taken for good, and it begins anew from there.

/// How many changes are looked at together. Up to so many, the result is the best possible one.
const MOST_CHANGES: usize = 512;

/// For each distance between the places in both sequences, in steps of two, the furthest place in the left one that a number of changes reaches. There is
/// `None` where that would be outside of a sequence.
type Reach = Vec<Option<usize>>;

/// Returns the indexes of equal elements of `left` and `right` in the order of both sequences, as many as possible as long as there are few changes.
pub(crate) fn equal_pairs(left: &[usize], right: &[usize]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let (mut left_start, mut right_start) = (0, 0);
    while let (Some(left_rest @ [_, ..]), Some(right_rest @ [_, ..])) = (left.get(left_start..), right.get(right_start..)) {
        let part = Part { left: left_rest, right: right_rest };
        let (found, (left_count, right_count)) = part.first_pairs();
        pairs.extend(found.into_iter().map(|(left_index, right_index)| (left_start + left_index, right_start + right_index)));
        left_start += left_count;
        right_start += right_count;
    }
    pairs
}

/// What is left of both sequences.
struct Part<'lines> {
    /// The left one.
    left: &'lines [usize],
    /// The right one.
    right: &'lines [usize],
}

impl Part<'_> {
    /// Returns the pairs of equal elements up to the end, or up to the best place that [`MOST_CHANGES`] reach, and the place in both sequences where they end.
    fn first_pairs(&self) -> (Vec<(usize, usize)>, (usize, usize)) {
        let mut reaches: Vec<Reach> = Vec::new();
        for changes in 0..=MOST_CHANGES {
            let before = reaches.last().map_or(&[][..], Vec::as_slice);
            let reach: Reach =
                (0..=changes).map(|index| self.start(before, changes, index).map(|(start, _)| start + self.equal_after(start, changes, index))).collect();
            let is_at_end = reach.iter().enumerate().any(|(index, left)| left.is_some_and(|place| self.is_end(place, changes, index)));
            reaches.push(reach);
            if is_at_end {
                break;
            }
        }
        self.trace_back(&reaches)
    }

    /// Returns the place in the left sequence that the change number `changes` leads to from one of the places `before` it, for the distance numbered `index`,
    /// and the number of the distance it comes from. There is no change before the first place.
    fn start(&self, before: &[Option<usize>], changes: usize, index: usize) -> Option<(usize, usize)> {
        if changes == 0 {
            return Some((0, 0));
        }
        let place_at = |number: usize| before.get(number).copied().flatten();
        let added = place_at(index).filter(|left| right_place(*left, changes, index) <= self.right.len()).map(|left| (left, index));
        let removed = index.checked_sub(1).and_then(|number| Some((place_at(number)? + 1, number))).filter(|(left, _)| *left <= self.left.len());
        added.max(removed)
    }

    /// Returns how many equal elements follow the place `start` of the left sequence and the one that belongs to it on the right.
    fn equal_after(&self, start: usize, changes: usize, index: usize) -> usize {
        let left = self.left.iter().skip(start);
        left.zip(self.right.iter().skip(right_place(start, changes, index))).take_while(|(one, other)| one == other).count()
    }

    /// Returns whether both sequences end at the place `left`.
    fn is_end(&self, left: usize, changes: usize, index: usize) -> bool {
        left == self.left.len() && right_place(left, changes, index) == self.right.len()
    }

    /// Returns the pairs on the way to the furthest place of the last of `reaches`, and that place in both sequences.
    fn trace_back(&self, reaches: &[Reach]) -> (Vec<(usize, usize)>, (usize, usize)) {
        let last = reaches.len().saturating_sub(1);
        let places = reaches.last().into_iter().flatten().enumerate().filter_map(|(index, left)| left.map(|place| (place, index)));
        let furthest = places.max_by_key(|(left, index)| left + right_place(*left, last, *index));
        let Some((left_end, mut index)) = furthest else { return (Vec::new(), (self.left.len(), self.right.len())) };
        let end = (left_end, right_place(left_end, last, index));
        let (mut pairs, mut left) = (Vec::new(), left_end);
        for changes in (0..=last).rev() {
            let before = changes.checked_sub(1).and_then(|earlier| reaches.get(earlier)).map_or(&[][..], Vec::as_slice);
            let Some((start, from)) = self.start(before, changes, index) else { break };
            pairs.extend((start..left).rev().map(|place| (place, right_place(place, changes, index))));
            index = from;
            left = before.get(from).copied().flatten().unwrap_or_default();
        }
        pairs.reverse();
        (pairs, end)
    }
}

/// Returns the place in the right sequence that belongs to the place `left` after `changes`, for the distance numbered `index`: with each number two more
/// elements of the left sequence than of the right one are passed, from all changes on the right to all on the left.
const fn right_place(left: usize, changes: usize, index: usize) -> usize {
    (left + changes).saturating_sub(2 * index)
}

#[cfg(test)]
#[path = "../tests/unit/shortest_changes.rs"]
mod tests;
