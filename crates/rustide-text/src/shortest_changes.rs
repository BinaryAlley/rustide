//! Finding what two sequences have in common, with the fewest changes that make one into the other.
//!
//! This is the greedy algorithm of Eugene W. Myers, "An O(ND) Difference Algorithm and Its Variations" (1986): after each further change it keeps, for every
//! distance between the places in both sequences, the furthest place that can be reached. Equal elements cost nothing. Its time grows with the square of the
//! number of changes, so after [`MOST_CHANGES`] the best place so far is taken for good, and it begins anew from there.
//!
//! Often several results have equally few changes. Which one is taken is a matter of COMPARE-002 for lines and of COMPARE-003 for words.

use std::collections::HashSet;

/// How many changes are looked at together. Up to so many, the result is the best possible one.
const MOST_CHANGES: usize = 512;

/// For each distance between the places in both sequences, in steps of two, the furthest place in the left one that a number of changes reaches. There is
/// `None` where that would be outside of a sequence.
type Reach = Vec<Option<usize>>;

/// Returns the indexes of equal elements of `left` and `right` in the order of both sequences, as many as possible as long as there are few changes.
pub(crate) fn equal_pairs(left: &[usize], right: &[usize]) -> Vec<(usize, usize)> {
    equal_pairs_until(left, right, || false)
}

/// Returns what [`equal_pairs`] does, or only the first of these pairs when `is_stopped` says meanwhile that they are no longer needed.
pub(crate) fn equal_pairs_until(left: &[usize], right: &[usize], is_stopped: impl Fn() -> bool) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    let (mut left_start, mut right_start) = (0, 0);
    while let (Some(left_rest @ [_, ..]), Some(right_rest @ [_, ..])) = (left.get(left_start..), right.get(right_start..)) {
        if is_stopped() {
            break;
        }
        let part = Part { left: left_rest, right: right_rest };
        let (found, (left_count, right_count)) = part.first_pairs(&is_stopped);
        pairs.extend(found.into_iter().map(|(left_index, right_index)| (left_start + left_index, right_start + right_index)));
        left_start += left_count;
        right_start += right_count;
    }
    pairs
}

/// Returns the indexes of equal elements of `left` and `right`, as many as possible, or none when `is_stopped` says meanwhile that they are no longer needed.
///
/// It looks from both ends at once until both ways meet. Among equally good results, what is before the meeting has its pairs as early as possible, and what
/// is behind it as late as possible. Long sequences are left to [`equal_pairs_until`], without the elements that only one of them has.
pub(crate) fn equal_pairs_from_both_ends(left: &[usize], right: &[usize], is_stopped: impl Fn() -> bool) -> Vec<(usize, usize)> {
    if left.len() + right.len() > 2 * MOST_CHANGES {
        return equal_pairs_of_shared(left, right, |one, other| equal_pairs_until(one, other, &is_stopped));
    }
    let reversed = |elements: &[usize]| elements.iter().rev().copied().collect::<Vec<usize>>();
    let (left_reversed, right_reversed) = (reversed(left), reversed(right));
    let (front, back) = (Part { left, right }, Part { left: &left_reversed, right: &right_reversed });
    let (mut front_reaches, mut back_reaches): (Vec<Reach>, Vec<Reach>) = (Vec::new(), Vec::new());
    while !is_stopped() {
        front_reaches.push(front.next_reach(&front_reaches));
        if let Some(index) = front.meeting(&front_reaches, &back_reaches, 0..front_reaches.len()) {
            let (mut pairs, (left_end, right_end)) = front.trace_back(&front_reaches, index);
            let back_rest = Part {
                left: left_reversed.get(..left.len().saturating_sub(left_end)).unwrap_or_default(),
                right: right_reversed.get(..right.len().saturating_sub(right_end)).unwrap_or_default(),
            };
            pairs.extend(from_the_end(&back_rest.first_pairs(&is_stopped).0, left.len(), right.len()));
            return pairs;
        }
        back_reaches.push(back.next_reach(&back_reaches));
        if let Some(index) = back.meeting(&back_reaches, &front_reaches, (0..back_reaches.len()).rev()) {
            let (back_pairs, (left_count, right_count)) = back.trace_back(&back_reaches, index);
            let front_rest = Part {
                left: left.get(..left.len().saturating_sub(left_count)).unwrap_or_default(),
                right: right.get(..right.len().saturating_sub(right_count)).unwrap_or_default(),
            };
            let (mut pairs, _) = front_rest.first_pairs(&is_stopped);
            pairs.extend(from_the_end(&back_pairs, left.len(), right.len()));
            return pairs;
        }
    }
    Vec::new()
}

/// Returns `pairs`, whose indexes count from the ends of two sequences of the given lengths, in order and counted from the starts.
fn from_the_end(pairs: &[(usize, usize)], left_length: usize, right_length: usize) -> impl Iterator<Item = (usize, usize)> {
    pairs.iter().rev().map(move |(left, right)| (left_length - 1 - left, right_length - 1 - right))
}

/// Returns what `find` does, which is not given the elements that only one side has: such an element is never in a pair, and without them, texts with nothing
/// in common are no work.
pub(crate) fn equal_pairs_of_shared(left: &[usize], right: &[usize], find: impl Fn(&[usize], &[usize]) -> Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let (left_elements, left_places) = elements_also_in(left, right);
    let (right_elements, right_places) = elements_also_in(right, left);
    let places_of = |(left_index, right_index): (usize, usize)| left_places.get(left_index).copied().zip(right_places.get(right_index).copied());
    find(&left_elements, &right_elements).into_iter().filter_map(places_of).collect()
}

/// Returns the pairs of equal elements that are to be beside each other, in order. `find` returns those of two sequences, as [`equal_pairs`] does.
pub(crate) fn matched_elements(left: &[usize], right: &[usize], find: impl Fn(&[usize], &[usize]) -> Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let prefix = left.iter().zip(right).take_while(|(one, other)| one == other).count();
    let (left_rest, right_rest) = (left.get(prefix..).unwrap_or_default(), right.get(prefix..).unwrap_or_default());
    let suffix = left_rest.iter().rev().zip(right_rest.iter().rev()).take_while(|(one, other)| one == other).count();
    let left_part = left_rest.get(..left_rest.len().saturating_sub(suffix)).unwrap_or_default();
    let right_part = right_rest.get(..right_rest.len().saturating_sub(suffix)).unwrap_or_default();
    let mut pairs: Vec<(usize, usize)> = (0..prefix).map(|index| (index, index)).collect();
    pairs.extend(find(left_part, right_part).into_iter().map(|(left_index, right_index)| (prefix + left_index, prefix + right_index)));
    pairs.extend((left.len() - suffix..left.len()).zip(right.len() - suffix..right.len()));
    put_changes_last(left, right, &mut pairs);
    pairs
}

/// Moves whatever only one side has as far down as it goes: an element of it that is equal to the one below it changes places with that. So of two equal lines
/// or words, one of them new, the second one is the new one.
fn put_changes_last(left: &[usize], right: &[usize], pairs: &mut [(usize, usize)]) {
    let mut next = (0, 0);
    for pair in pairs {
        let is_on_one_side = (pair.0 > next.0) != (pair.1 > next.1);
        if is_on_one_side && left.get(next.0) == right.get(next.1) {
            *pair = next;
        }
        next = (pair.0 + 1, pair.1 + 1);
    }
}
/// Returns those of `elements` that are in `others` too, and the index that each of them has in `elements`.
fn elements_also_in(elements: &[usize], others: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let known: HashSet<usize> = others.iter().copied().collect();
    elements.iter().enumerate().filter(|(_, element)| known.contains(element)).map(|(index, element)| (*element, index)).unzip()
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
    /// Once `is_stopped` says so, it is the best place so far.
    fn first_pairs(&self, is_stopped: &impl Fn() -> bool) -> (Vec<(usize, usize)>, (usize, usize)) {
        let mut reaches: Vec<Reach> = Vec::new();
        for changes in 0..=MOST_CHANGES {
            let reach = self.next_reach(&reaches);
            let is_at_end = reach.iter().enumerate().any(|(index, left)| left.is_some_and(|place| self.is_end(place, changes, index)));
            reaches.push(reach);
            if is_at_end || is_stopped() {
                break;
            }
        }
        let last = reaches.len().saturating_sub(1);
        let places = reaches.last().into_iter().flatten().enumerate().filter_map(|(index, left)| left.map(|place| (place, index)));
        let furthest = places.max_by_key(|(left, index)| left + right_place(*left, last, *index));
        furthest.map_or_else(|| (Vec::new(), (self.left.len(), self.right.len())), |(_, index)| self.trace_back(&reaches, index))
    }

    /// Returns the furthest places that one change more reaches than the last of `reaches`, or none at all for the first of them.
    fn next_reach(&self, reaches: &[Reach]) -> Reach {
        let (changes, before) = (reaches.len(), reaches.last().map_or(&[][..], Vec::as_slice));
        (0..=changes).map(|index| self.start(before, changes, index).map(|(start, _)| start + self.equal_after(start, changes, index))).collect()
    }

    /// Returns the first of `indexes` at whose distance the last of `reaches` meets the last of `other_reaches`, which counts from the other end.
    fn meeting(&self, reaches: &[Reach], other_reaches: &[Reach], mut indexes: impl Iterator<Item = usize>) -> Option<usize> {
        let (reach, other) = (reaches.last()?, other_reaches.last()?);
        // The number of the same distance from the other end; both count the changes on the left less those on the right, twice the number less all changes.
        let sum = (self.left.len() + reaches.len() + other_reaches.len()).checked_sub(self.right.len() + 2)?;
        let is_met = |index: &usize| {
            let other_index = (sum % 2 == 0).then(|| (sum / 2).checked_sub(*index)).flatten();
            let other_place = other_index.and_then(|number| other.get(number)).copied().flatten();
            reach.get(*index).copied().flatten().zip(other_place).is_some_and(|(place, other_place)| place + other_place >= self.left.len())
        };
        indexes.find(is_met)
    }

    /// Returns the place in the left sequence that the change number `changes` leads to from one of the places `before` it, for the distance numbered `index`,
    /// and the number of the distance it comes from. There is no change before the first place. When both kinds of change lead equally far, the last one is
    /// on the left, so that elements of the left sequence have their partners as early as possible.
    fn start(&self, before: &[Option<usize>], changes: usize, index: usize) -> Option<(usize, usize)> {
        if changes == 0 {
            return Some((0, 0));
        }
        let place_at = |number: usize| before.get(number).copied().flatten();
        let added = place_at(index).filter(|left| right_place(*left, changes, index) <= self.right.len()).map(|left| (left, index));
        let removed = index.checked_sub(1).and_then(|number| Some((place_at(number)? + 1, number))).filter(|(left, _)| *left <= self.left.len());
        if removed.map(|(left, _)| left) >= added.map(|(left, _)| left) { removed } else { added }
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

    /// Returns the pairs on the way to the place that the last of `reaches` has for the distance numbered `index`, and that place in both sequences.
    fn trace_back(&self, reaches: &[Reach], index: usize) -> (Vec<(usize, usize)>, (usize, usize)) {
        let (last, mut index) = (reaches.len().saturating_sub(1), index);
        let left_end = reaches.last().and_then(|reach| reach.get(index)).copied().flatten().unwrap_or_default();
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
