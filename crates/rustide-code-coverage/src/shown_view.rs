//! The [`ShownView`] type.

/// One of the views of the window (COVERAGE-050).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ShownView {
    /// The table of classes.
    #[default]
    Coverage,
    /// The numbers of the whole run.
    Summary,
    /// The methods that are complex and badly tested.
    RiskHotspots,
    /// The lines of the output.
    Log,
}

impl ShownView {
    /// Every view, in the order of the tabs.
    pub(crate) const ALL: [Self; 4] = [Self::Coverage, Self::Summary, Self::RiskHotspots, Self::Log];

    /// Returns what commands and states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Coverage => "coverage",
            Self::Summary => "summary",
            Self::RiskHotspots => "risk-hotspots",
            Self::Log => "log",
        }
    }

    /// Returns the text of its tab.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Coverage => "Coverage",
            Self::Summary => "Summary",
            Self::RiskHotspots => "Risk Hotspots",
            Self::Log => "Log",
        }
    }

    /// Returns the view that [`Self::name`] calls `name`, if there is one.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|view| view.name() == name)
    }
}
