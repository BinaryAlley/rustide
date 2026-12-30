//! The [`ShareBar`] type.

/// The bar beside the text of a cell that shows a share of a whole, such as the lines that ran of those that can run ([`crate::ListCell::with_share_bar`]):
/// the share from the left in one color and the rest in another (COVERAGE-053).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareBar {
    /// There is no whole to have a share of, so the bar has one color that says neither.
    Empty,
    /// This many thousandths of the whole.
    Thousandths(u16),
}

impl ShareBar {
    /// Returns the bar for `part` of `whole`. A part of less than a thousandth leaves nothing, and only the whole fills the bar, as the text beside it says.
    pub fn of(part: u64, whole: u64) -> Self {
        let share = u128::from(part.min(whole)).saturating_mul(1000).checked_div(u128::from(whole));
        share.map_or(Self::Empty, |thousandths| Self::Thousandths(u16::try_from(thousandths).unwrap_or(1000)))
    }

    /// Returns which part of the bar's width the share takes, from 0 to 1, or `None` when there is no whole.
    pub(crate) fn fraction(self) -> Option<f32> {
        match self {
            Self::Empty => None,
            Self::Thousandths(thousandths) => Some((f32::from(thousandths) / 1000.0).min(1.0)),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/share_bar.rs"]
mod tests;
