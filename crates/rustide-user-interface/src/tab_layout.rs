//! The [`TabLayout`] type.

/// How the document tab strip lays out its tabs (DOCWELL-017, DOCWELL-034, DOCWELL-035).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TabLayout {
    /// One row; the tabs that do not fit are hidden and reached through the tab list.
    #[default]
    SingleRow,
    /// As many rows as it takes to show every tab.
    MultipleRows,
}

impl TabLayout {
    /// Returns the layout named `name`, as automation writes it: `single-row` or `multiple-rows`.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "single-row" => Some(Self::SingleRow),
            "multiple-rows" => Some(Self::MultipleRows),
            _ => None,
        }
    }

    /// Returns the layout's name, as automation writes it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::SingleRow => "single-row",
            Self::MultipleRows => "multiple-rows",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/tab_layout.rs"]
mod tests;
