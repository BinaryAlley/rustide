//! The [`MergeBlockColors`] type: how a block of a merge looks in one of the three texts (MERGEEDITOR-023, MERGEEDITOR-026).

use rustide_editor_view::HatchSlant;
use rustide_text::{MergeBlock, MergeBlockKind, MergeSide};
use rustide_theme::{ThemeColor, ThemeColors};

use crate::{SegmentState, TakenSides, merge_part::MergePart};

/// The colors of a block in one of the texts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MergeBlockColors {
    /// What fills its lines.
    pub(crate) fill: Option<ThemeColor>,
    /// The color of its text, where that is dimmed.
    pub(crate) text: Option<ThemeColor>,
    /// What fills its changed words, where they are marked.
    pub(crate) word: Option<ThemeColor>,
    /// The thin lines in place of the lines that it lacks.
    pub(crate) hatch: (ThemeColor, HatchSlant),
}

impl MergeBlockColors {
    /// Returns how `block`, of which `state` is known, looks in the text of `part`.
    pub(crate) fn new(part: MergePart, block: &MergeBlock, state: SegmentState, colors: &ThemeColors) -> Self {
        match part.side() {
            None => Self::in_result(state, colors),
            Some(side) if state.is_open => {
                Self { fill: Some(colors.merge_open_line), text: None, word: Some(colors.merge_open_word), hatch: (colors.merge_open_hatch, slant_of(side)) }
            }
            Some(side) => Self::of_side(side, block, state, colors),
        }
    }

    /// Returns how lines written by hand outside of every block look in the text of `part`: they are green, and the upper texts have only room beside them
    /// (MERGEEDITOR-042).
    pub(crate) fn of_written_lines(part: MergePart, colors: &ThemeColors) -> Self {
        let fill = (part == MergePart::Result).then_some(colors.merge_taken_line);
        Self { fill, text: None, word: None, hatch: (colors.merge_decided_hatch, part.side().map_or(HatchSlant::Crossed, slant_of)) }
    }

    /// Returns how a block of which `state` is known looks in the result.
    fn in_result(state: SegmentState, colors: &ThemeColors) -> Self {
        if state.is_open {
            return Self { fill: Some(colors.merge_open_result), text: None, word: None, hatch: (colors.merge_open_hatch, HatchSlant::Crossed) };
        }
        let hatch = match state.taken {
            // The side that is taken lacks the lines, so its own room goes on here.
            TakenSides::One(side) => (colors.merge_taken_hatch, slant_of(side)),
            TakenSides::Nothing | TakenSides::BothFrom(_) => (colors.merge_decided_hatch, HatchSlant::Crossed),
        };
        Self { fill: Some(colors.merge_taken_line), text: None, word: None, hatch }
    }

    /// Returns how `block`, which is decided, looks in the text of `side`.
    fn of_side(side: MergeSide, block: &MergeBlock, state: SegmentState, colors: &ThemeColors) -> Self {
        let is_taken = state.taken.has(side);
        let is_only_one = state.taken == TakenSides::One(side);
        let hatch = (if is_only_one { colors.merge_taken_hatch } else { colors.merge_decided_hatch }, slant_of(side));
        let plain = Self { fill: None, text: None, word: None, hatch };
        match block.kind {
            // The side did not change the lines, so there is nothing to mark.
            MergeBlockKind::Incoming | MergeBlockKind::Current if !block.offers(side) => plain,
            // Its box is at the incoming text, which stands for both.
            MergeBlockKind::Both if side == MergeSide::Current && state.taken != TakenSides::Nothing => {
                Self { fill: Some(colors.merge_equal_line), hatch: (colors.merge_taken_hatch, slant_of(side)), ..plain }
            }
            MergeBlockKind::Conflict | MergeBlockKind::Incoming | MergeBlockKind::Current | MergeBlockKind::Both if is_taken => {
                Self { fill: Some(colors.merge_taken_line), word: Some(colors.merge_taken_word), ..plain }
            }
            MergeBlockKind::Conflict | MergeBlockKind::Incoming | MergeBlockKind::Current | MergeBlockKind::Both => {
                Self { text: Some(colors.merge_left_out_text), word: Some(colors.merge_left_out_word), ..plain }
            }
        }
    }
}

/// Returns how the thin lines run in the text of `side`.
const fn slant_of(side: MergeSide) -> HatchSlant {
    match side {
        MergeSide::Incoming => HatchSlant::Falling,
        MergeSide::Current => HatchSlant::Rising,
    }
}

#[cfg(test)]
#[path = "../tests/unit/merge_block_colors.rs"]
mod tests;
