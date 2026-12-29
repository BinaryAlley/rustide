//! The [`MergeLook`] type: how a merge editor is arranged and what it marks (MERGEEDITOR-014, MERGEEDITOR-015, MERGEEDITOR-024, MERGEEDITOR-053).

/// The least share of the room that a part of the merge editor has.
const LEAST_SHARE: f32 = 0.05;

/// How the three texts are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MergeLayout {
    /// The incoming and the current text beside each other, and the result below them.
    Mixed,
    /// Incoming, result and current side by side.
    Vertical,
    /// The same three below each other.
    Horizontal,
}

impl MergeLayout {
    /// Returns the name that the state has for it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Mixed => "mixed",
            Self::Vertical => "vertical",
            Self::Horizontal => "horizontal",
        }
    }

    /// Returns the shares of the room before both splitters at first: the result is a little less high than the texts above it, or all three are equally large.
    const fn first_shares(self) -> [f32; 2] {
        match self {
            Self::Mixed => [0.5, 0.53],
            Self::Vertical | Self::Horizontal => [1.0 / 3.0, 2.0 / 3.0],
        }
    }
}

/// A splitter between two parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MergeSplitter {
    /// The one between the upper texts, or behind the first of three parts.
    First,
    /// The one above the result, or in front of the last of three parts.
    Second,
}

impl MergeSplitter {
    /// Both.
    pub(crate) const ALL: [Self; 2] = [Self::First, Self::Second];

    /// Returns the name that the command and the state have for it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
        }
    }

    /// Returns that of `shares` which is before it.
    const fn share_of(self, shares: [f32; 2]) -> f32 {
        let [first, second] = shares;
        match self {
            Self::First => first,
            Self::Second => second,
        }
    }
}

/// How a merge editor is arranged and what it marks. Each tab has its own, which nothing keeps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MergeLook {
    /// How the texts are arranged.
    pub(crate) layout: MergeLayout,
    /// Whether only conflicts have colors and boxes.
    pub(crate) shows_conflicts_only: bool,
    /// Whether the changed words are marked.
    pub(crate) marks_words: bool,
    /// The shares of the room before both splitters in the present layout.
    shares: [f32; 2],
}

impl Default for MergeLook {
    fn default() -> Self {
        let layout = MergeLayout::Mixed;
        Self { layout, shows_conflicts_only: false, marks_words: true, shares: layout.first_shares() }
    }
}

impl MergeLook {
    /// Arranges the texts as `layout` says, with its sizes as they are at first. The present layout keeps its sizes.
    pub(crate) fn arrange(&mut self, layout: MergeLayout) {
        if self.layout != layout {
            self.layout = layout;
            self.shares = layout.first_shares();
        }
    }

    /// Returns the share of the room that is before `splitter`.
    pub(crate) fn share(&self, splitter: MergeSplitter) -> f32 {
        splitter.share_of(self.shares)
    }

    /// Returns the share that is before `splitter` at first.
    pub(crate) fn first_share(&self, splitter: MergeSplitter) -> f32 {
        splitter.share_of(self.layout.first_shares())
    }

    /// Gives what is before `splitter` the share `share` of the room, so that every part keeps its least size.
    pub(crate) fn move_splitter(&mut self, splitter: MergeSplitter, share: f32) {
        let [first, second] = self.shares;
        // In the mixed layout the splitters cross each other, so neither is in the way of the other.
        let (least_second, greatest_first) = match self.layout {
            MergeLayout::Mixed => (LEAST_SHARE, 1.0 - LEAST_SHARE),
            MergeLayout::Vertical | MergeLayout::Horizontal => (first + LEAST_SHARE, second - LEAST_SHARE),
        };
        self.shares = match splitter {
            MergeSplitter::First => [share.min(greatest_first).max(LEAST_SHARE), second],
            MergeSplitter::Second => [first, share.max(least_second).min(1.0 - LEAST_SHARE)],
        };
    }

    /// Returns whether `splitter` stands between parts that are side by side, so that it is dragged to the left and the right.
    pub(crate) fn is_upright(&self, splitter: MergeSplitter) -> bool {
        match self.layout {
            MergeLayout::Mixed => splitter == MergeSplitter::First,
            MergeLayout::Vertical => true,
            MergeLayout::Horizontal => false,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/merge_look.rs"]
mod tests;
