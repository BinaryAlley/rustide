//! The [`MemberMeasures`] type.

use std::collections::BTreeMap;

/// How complex a member is, as its branches say (COVERAGE-071). The numbers are of the compiled code. There can be millions of members, so this is small.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MemberMeasures {
    /// The cyclomatic complexity: the number of independent ways through the member.
    pub(crate) cyclomatic: u32,
    /// The `NPath` complexity: the number of all ways, or the greatest number that fits.
    pub(crate) npath: u32,
}

impl MemberMeasures {
    /// Returns the measures of a member whose branches begin at `offsets`, the places in its compiled code, one for each branch. Those that begin at the same
    /// place are the ways out of one decision.
    pub(crate) fn of_branches(offsets: impl IntoIterator<Item = i64>) -> Self {
        let mut ways: BTreeMap<i64, u32> = BTreeMap::new();
        for offset in offsets {
            let count = ways.entry(offset).or_default();
            *count = count.saturating_add(1);
        }
        let start = Self { cyclomatic: 1, npath: 1 };
        ways.into_values().fold(start, |measures, count| Self {
            cyclomatic: measures.cyclomatic.saturating_add(count.saturating_sub(1)),
            npath: measures.npath.saturating_mul(count.max(1)),
        })
    }

    /// Returns the greater number of each kind, for a member that was compiled for several target frameworks.
    pub(crate) fn greatest(self, other: Self) -> Self {
        Self { cyclomatic: self.cyclomatic.max(other.cyclomatic), npath: self.npath.max(other.npath) }
    }

    /// Returns the crap score of the member when `covered` of its `coverable` lines ran: high for complex code with few tests. A member without lines has
    /// nothing that could be tested.
    #[expect(clippy::cast_precision_loss, reason = "no member has so many lines that a share of them would be another one")]
    pub(crate) fn crap_score(self, covered: usize, coverable: usize) -> f64 {
        let complexity = f64::from(self.cyclomatic);
        let missed = if coverable == 0 { 0.0 } else { 1.0 - covered.min(coverable) as f64 / coverable as f64 };
        (complexity * complexity).mul_add(missed.powi(3), complexity)
    }
}

#[cfg(test)]
#[path = "../tests/unit/member_measures.rs"]
mod tests;
