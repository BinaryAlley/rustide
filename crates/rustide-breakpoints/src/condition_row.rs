//! The [`ConditionRow`] type: the rows of conditions in the box Breakpoint Settings (BREAKPOINT-092, BREAKPOINT-093).

use rustide_commands::CommandArguments;
use rustide_workspace::{BreakpointSettings, ExpressionKind, HitComparison};

use crate::condition_commands::{COUNT, EXPRESSION, HITS, WHEN};

/// A condition as the box shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConditionRow {
    /// What it is about.
    pub(crate) kind: ConditionKind,
    /// What has to be so of it.
    pub(crate) comparison: ConditionComparison,
    /// The expression, or the number of hits.
    pub(crate) text: String,
}

/// What a condition is about. The rows have the order of the kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ConditionKind {
    /// An expression of the program.
    Expression,
    /// How often the breakpoint was hit.
    HitCount,
}

/// What has to be so of an expression or of the number of hits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConditionComparison {
    /// The expression is true.
    IsTrue,
    /// The expression has another value than before.
    HasChanged,
    /// The hits are as many as the number.
    Equal,
    /// The hits are a multiple of the number.
    MultipleOf,
    /// The hits are as many as the number or more.
    AtLeast,
}

impl ConditionKind {
    /// Every kind.
    pub(crate) const ALL: [Self; 2] = [Self::Expression, Self::HitCount];

    /// Returns what commands and states call it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Expression => "expression",
            Self::HitCount => "hitCount",
        }
    }

    /// Returns the kind that is called `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// Returns what the list of the kinds calls it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Expression => "Conditional Expression",
            Self::HitCount => "Hit Count",
        }
    }

    /// Returns what the empty text box shows.
    pub(crate) const fn example(self) -> &'static str {
        match self {
            Self::Expression => "Example: x == 5",
            Self::HitCount => "Example: 5",
        }
    }

    /// Returns its comparisons, the one of a new condition first.
    pub(crate) const fn comparisons(self) -> &'static [ConditionComparison] {
        match self {
            Self::Expression => &[ConditionComparison::IsTrue, ConditionComparison::HasChanged],
            Self::HitCount => &[ConditionComparison::Equal, ConditionComparison::MultipleOf, ConditionComparison::AtLeast],
        }
    }

    /// Returns the comparison of a new condition.
    pub(crate) const fn first_comparison(self) -> ConditionComparison {
        match self {
            Self::Expression => ConditionComparison::IsTrue,
            Self::HitCount => ConditionComparison::Equal,
        }
    }
}

impl ConditionComparison {
    /// Returns what commands and states call it: as the arguments of `debug.set-breakpoint-conditions` do.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::IsTrue => ExpressionKind::IsTrue.name(),
            Self::HasChanged => ExpressionKind::HasChanged.name(),
            Self::Equal => HitComparison::Equal.name(),
            Self::MultipleOf => HitComparison::MultipleOf.name(),
            Self::AtLeast => HitComparison::AtLeast.name(),
        }
    }

    /// Returns the comparison that is called `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        ConditionKind::ALL.into_iter().flat_map(ConditionKind::comparisons).copied().find(|comparison| comparison.name() == name)
    }

    /// Returns what the list of the comparisons calls it.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::IsTrue => "Is true",
            Self::HasChanged => "When changed",
            Self::Equal => "=",
            Self::MultipleOf => "Is a multiple of",
            Self::AtLeast => ">=",
        }
    }

    /// Returns the kind of condition that it belongs to.
    pub(crate) const fn kind(self) -> ConditionKind {
        match self {
            Self::IsTrue | Self::HasChanged => ConditionKind::Expression,
            Self::Equal | Self::MultipleOf | Self::AtLeast => ConditionKind::HitCount,
        }
    }
}

impl From<ExpressionKind> for ConditionComparison {
    fn from(kind: ExpressionKind) -> Self {
        match kind {
            ExpressionKind::IsTrue => Self::IsTrue,
            ExpressionKind::HasChanged => Self::HasChanged,
        }
    }
}

impl From<HitComparison> for ConditionComparison {
    fn from(comparison: HitComparison) -> Self {
        match comparison {
            HitComparison::Equal => Self::Equal,
            HitComparison::MultipleOf => Self::MultipleOf,
            HitComparison::AtLeast => Self::AtLeast,
        }
    }
}

impl ConditionRow {
    /// Returns the conditions that `settings` have, in the order of their kinds.
    pub(crate) fn all_of(settings: &BreakpointSettings) -> Vec<Self> {
        let expression = settings.expression.as_ref().map(|expression| Self {
            kind: ConditionKind::Expression,
            comparison: expression.kind().into(),
            text: expression.text().to_owned(),
        });
        let hits = settings.hit_condition.map(|condition| Self {
            kind: ConditionKind::HitCount,
            comparison: condition.comparison().into(),
            text: condition.count().to_string(),
        });
        expression.into_iter().chain(hits).collect()
    }

    /// Returns `arguments` with what makes `debug.set-breakpoint-conditions` set `rows`, which have different kinds, and no other condition.
    pub(crate) fn add_to(rows: &[Self], arguments: CommandArguments) -> CommandArguments {
        rows.iter().fold(arguments, |arguments, row| {
            let (text, comparison) = match row.kind {
                ConditionKind::Expression => (EXPRESSION.name, WHEN.name),
                ConditionKind::HitCount => (COUNT.name, HITS.name),
            };
            // Spaces around a number are no part of it; an expression is taken as it was typed.
            let said = if row.kind == ConditionKind::HitCount { row.text.trim() } else { &row.text };
            arguments.with(text, said.to_owned()).with(comparison, row.comparison.name())
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/condition_row.rs"]
mod tests;
