//! The [`GraphKind`] type: the graphs below the ruler (DIAGTOOLS-040).

use rustide_theme::{LogicalPixels, ThemeMetrics};

/// A graph on the time line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum GraphKind {
    /// The track with the stretches that the program ran.
    Events,
    /// The memory of the process.
    Memory,
    /// The use of the processor.
    Processor,
}

impl GraphKind {
    /// Every graph, from top to bottom.
    pub(crate) const ALL: [Self; 3] = [Self::Events, Self::Memory, Self::Processor];

    /// Returns what commands and states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Events => "events",
            Self::Memory => "memory",
            Self::Processor => "processor",
        }
    }

    /// Returns its heading. That of the memory has its unit only when it `has_values` (DIAGTOOLS-042).
    pub(crate) const fn heading(self, has_values: bool) -> &'static str {
        match (self, has_values) {
            (Self::Events, _) => "Events",
            (Self::Memory, true) => "Process Memory (MB)",
            (Self::Memory, false) => "Process Memory",
            (Self::Processor, _) => "CPU (% of all processors)",
        }
    }

    /// Returns how high it is.
    pub(crate) const fn height(self, metrics: &ThemeMetrics) -> LogicalPixels {
        match self {
            Self::Events => metrics.diagnostic_track_height,
            Self::Memory | Self::Processor => metrics.diagnostic_graph_height,
        }
    }

    /// Returns the graph that a command calls `name`.
    ///
    /// # Errors
    ///
    /// Returns that there is none, with the names of those that there are.
    pub(crate) fn named(name: &str) -> Result<Self, String> {
        let names = || Self::ALL.map(Self::name).join(", ");
        Self::ALL.into_iter().find(|graph| graph.name() == name).ok_or_else(|| format!("There is no graph called \"{name}\". There are: {}.", names()))
    }
}

#[cfg(test)]
#[path = "../tests/unit/graph_kind.rs"]
mod tests;
