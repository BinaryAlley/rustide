//! The [`PossibleChanges`], [`ButtonAnswer`] and [`ChangeBasis`] types.

use std::{cell::RefCell, collections::BTreeSet, sync::Arc};

use crate::solution_packages::SolutionPackages;

/// What the two buttons below the table of the projects can do now, which is drawn with each frame. Finding that out looks at every checked project, so it is
/// kept until the packages, the checks, the selected package or its chosen version are others (NUGET-102).
#[derive(Debug, Default)]
pub(crate) struct PossibleChanges(RefCell<Option<(ChangeBasis, ButtonAnswer)>>);

/// Which of the buttons can do something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ButtonAnswer {
    /// Whether a checked project can get the chosen version.
    pub(crate) can_install: bool,
    /// Whether the package can be taken out of a checked project.
    pub(crate) can_uninstall: bool,
}

/// Everything that the answer depends on.
#[derive(Debug, Clone)]
pub(crate) struct ChangeBasis {
    /// The packages of the solution.
    pub(crate) packages: Option<Arc<SolutionPackages>>,
    /// The places of the checked projects.
    pub(crate) checked: Arc<BTreeSet<usize>>,
    /// The name and the chosen version of the selected package.
    pub(crate) selected: Option<(String, Option<String>)>,
}

impl PossibleChanges {
    /// Returns what the buttons can do by `basis`, which `find_out` tells when it is not known yet.
    pub(crate) fn answer(&self, basis: ChangeBasis, find_out: impl FnOnce() -> ButtonAnswer) -> ButtonAnswer {
        let known = self.0.borrow().as_ref().filter(|(before, _)| before.is_same(&basis)).map(|(_, answer)| *answer);
        known.unwrap_or_else(|| {
            let answer = find_out();
            self.0.replace(Some((basis, answer)));
            answer
        })
    }
}

impl ChangeBasis {
    /// Returns whether `other` leads to the same answer. Neither the packages nor the checks are ever changed in place, so it is enough to see that they are
    /// the same ones, however many there are.
    fn is_same(&self, other: &Self) -> bool {
        let has_same_packages = match (&self.packages, &other.packages) {
            (Some(own), Some(others)) => Arc::ptr_eq(own, others),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        has_same_packages && Arc::ptr_eq(&self.checked, &other.checked) && self.selected == other.selected
    }
}

#[cfg(test)]
#[path = "../tests/unit/possible_changes.rs"]
mod tests;
