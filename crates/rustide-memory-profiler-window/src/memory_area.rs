//! The [`MemoryArea`] and [`AreaSizes`] types.

use rustide_theme::{ThemeColor, ThemeColors};

/// One of the areas on top of each other in the graph of the memory (MEMPROF-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MemoryArea {
    /// The large objects and those that never move.
    LargeAndPinned,
    /// The objects that have survived two collections.
    Generation2,
    /// The objects that have survived one.
    Generation1,
    /// The youngest objects that the last collection has left.
    Generation0,
    /// What the program has allocated since the last collection.
    Allocated,
    /// The rest of the private bytes of the process.
    Unmanaged,
}

impl MemoryArea {
    /// All of them, from below.
    pub(crate) const ALL: [Self; 6] = [Self::LargeAndPinned, Self::Generation2, Self::Generation1, Self::Generation0, Self::Allocated, Self::Unmanaged];

    /// Returns its name in the state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::LargeAndPinned => "largeAndPinned",
            Self::Generation2 => "generation2",
            Self::Generation1 => "generation1",
            Self::Generation0 => "generation0",
            Self::Allocated => "allocated",
            Self::Unmanaged => "unmanaged",
        }
    }

    /// Returns what the legend calls it (MEMPROF-022).
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::LargeAndPinned => "Large and pinned objects",
            Self::Generation2 => "Generation 2",
            Self::Generation1 => "Generation 1",
            Self::Generation0 => "Generation 0",
            Self::Allocated => "Allocated since collection",
            Self::Unmanaged => "Unmanaged (estimate)",
        }
    }

    /// Returns its color.
    pub(crate) const fn color(self, colors: &ThemeColors) -> ThemeColor {
        let [large, second, first, youngest, allocated, unmanaged] = colors.memory_profiler_areas;
        match self {
            Self::LargeAndPinned => large,
            Self::Generation2 => second,
            Self::Generation1 => first,
            Self::Generation0 => youngest,
            Self::Allocated => allocated,
            Self::Unmanaged => unmanaged,
        }
    }
}

/// How many bytes each area has at one time, in the order of [`MemoryArea::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct AreaSizes(pub(crate) [u64; 6]);

impl AreaSizes {
    /// Returns the areas from below, each with its bytes.
    pub(crate) fn each(self) -> impl DoubleEndedIterator<Item = (MemoryArea, u64)> {
        MemoryArea::ALL.into_iter().zip(self.0)
    }

    /// Returns the bytes of all of them.
    pub(crate) fn total(self) -> u64 {
        self.0.iter().fold(0, |sum: u64, bytes| sum.saturating_add(*bytes))
    }
}
