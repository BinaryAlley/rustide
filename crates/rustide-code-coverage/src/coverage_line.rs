//! The [`LineKind`], [`MemberLine`] and [`CoverageLine`] types, and how the lines of several members become those of a file.

use std::cmp::Ordering;

/// What the last run says about a line (COVERAGE-020), from the worst to the best.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LineKind {
    /// It did not run.
    Uncovered,
    /// It ran, but not all of it, or not all of its branches were taken.
    PartiallyCovered,
    /// All of it ran.
    Covered,
}

impl LineKind {
    /// Returns the name that automation shows.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Uncovered => "uncovered",
            Self::PartiallyCovered => "partiallyCovered",
            Self::Covered => "covered",
        }
    }
}

/// A line as one member of a class has it. There can be millions, so it is small (COVERAGE-101).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MemberLine {
    /// The number of the line, counted from one.
    pub(crate) line: u32,
    /// How often it ran, as far as the number goes.
    pub(crate) hits: u32,
    /// How many of its branches were taken.
    pub(crate) covered_branches: u16,
    /// How many branches it has.
    pub(crate) branches: u16,
}

/// A line as its file has it, with everything that the members which share it say.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CoverageLine {
    /// The number of the line, counted from one.
    pub(crate) line: u32,
    /// How often it ran: the most of any member on it.
    pub(crate) hits: u32,
    /// How many of its branches were taken.
    pub(crate) covered_branches: u32,
    /// How many branches it has.
    pub(crate) branches: u32,
    /// Whether a member on it did not run, such as a lambda expression that nothing called.
    pub(crate) has_missed_part: bool,
}

impl CoverageLine {
    /// Returns what the numbers mean.
    pub(crate) const fn kind(&self) -> LineKind {
        if self.hits == 0 {
            LineKind::Uncovered
        } else if self.has_missed_part || self.covered_branches < self.branches {
            LineKind::PartiallyCovered
        } else {
            LineKind::Covered
        }
    }

    /// Returns the tooltip of the line's bar, in the words of COVERAGE-022.
    pub(crate) fn tooltip(&self) -> String {
        let taken = format!("{} of {} branches", self.covered_branches, self.branches);
        let times = if self.hits == 1 { "ran once".to_owned() } else { format!("ran {} times", self.hits) };
        match self.kind() {
            LineKind::Uncovered => "Not covered: no test ran this line".to_owned(),
            LineKind::PartiallyCovered if self.covered_branches < self.branches => format!("Partially covered: {taken}, {times}"),
            LineKind::PartiallyCovered => format!("Partially covered: a part of the line did not run, the rest {times}"),
            LineKind::Covered if self.branches > 0 => format!("Covered: {taken}, {times}"),
            LineKind::Covered => format!("Covered: {times}"),
        }
    }

    /// Returns the line as `member` has it alone.
    fn of_member(member: MemberLine) -> Self {
        Self {
            line: member.line,
            hits: member.hits,
            covered_branches: u32::from(member.covered_branches),
            branches: u32::from(member.branches),
            has_missed_part: false,
        }
    }

    /// Adds what `member`, another member on the same line, says.
    fn add_member(&mut self, member: MemberLine) {
        self.has_missed_part = self.has_missed_part || (self.hits == 0) != (member.hits == 0);
        self.hits = self.hits.max(member.hits);
        self.covered_branches = self.covered_branches.saturating_add(u32::from(member.covered_branches));
        self.branches = self.branches.saturating_add(u32::from(member.branches));
    }

    /// Compares how well the line is covered in two assemblies that have the same file.
    fn compare_coverage(&self, other: &Self) -> Ordering {
        self.kind().cmp(&other.kind()).then(self.covered_branches.cmp(&other.covered_branches)).then(self.hits.cmp(&other.hits))
    }
}

/// Returns the lines of one file in one assembly, in order, from those of its members in any order. Members can share a line, as a lambda expression does with
/// the method around it: the line is covered when all of them ran.
pub(crate) fn lines_of_members(mut members: Vec<MemberLine>) -> Vec<CoverageLine> {
    members.sort_by_key(|member| member.line);
    let mut lines: Vec<CoverageLine> = Vec::with_capacity(members.len());
    for member in members {
        match lines.last_mut() {
            Some(last) if last.line == member.line => last.add_member(member),
            Some(_) | None => lines.push(CoverageLine::of_member(member)),
        }
    }
    lines
}

/// Returns the lines of a file that several assemblies were built from: each line as in the assembly that covers it best, since a test reached it there.
pub(crate) fn best_lines(assemblies: Vec<Vec<CoverageLine>>) -> Vec<CoverageLine> {
    let mut assemblies = assemblies.into_iter();
    let first = assemblies.next().unwrap_or_default();
    assemblies.fold(first, |best, other| {
        let mut all = best;
        all.extend(other);
        // The best of the same line comes first and stays.
        all.sort_by(|left, right| left.line.cmp(&right.line).then(right.compare_coverage(left)));
        all.dedup_by_key(|line| line.line);
        all
    })
}

#[cfg(test)]
#[path = "../tests/unit/coverage_line.rs"]
mod tests;
