//! When a snapshot is taken by itself (MEMPROF-026).

use rustide_commands::CommandArguments;
use rustide_user_interface::SessionTime;
use serde_json::{Map, Value};

/// The bytes of a megabyte.
const MEGABYTE: u64 = 1_024 * 1_024;

/// How many milliseconds after a snapshot no condition takes another.
const SHORTEST_PAUSE: f64 = 10_000.0;

/// The largest number that can be given.
const LARGEST_NUMBER: u32 = 1_000_000;

/// One of the numbers of a condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConditionKind {
    /// The memory has grown by so many megabytes.
    GrownMegabytes,
    /// It has grown by so many percent.
    GrownPercent,
    /// It has passed so many megabytes.
    PassedMegabytes,
    /// So many minutes have gone by.
    Minutes,
    /// No more than so many snapshots are taken.
    Most,
}

impl ConditionKind {
    /// All of them, as the dialog lists them.
    pub(crate) const ALL: [Self; 5] = [Self::GrownMegabytes, Self::GrownPercent, Self::PassedMegabytes, Self::Minutes, Self::Most];

    /// Returns its name in commands and in the state.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::GrownMegabytes => "grown-megabytes",
            Self::GrownPercent => "grown-percent",
            Self::PassedMegabytes => "passed-megabytes",
            Self::Minutes => "minutes",
            Self::Most => "most",
        }
    }

    /// Returns what the dialog says before the number and behind it.
    pub(crate) const fn words(self) -> (&'static str, &'static str) {
        match self {
            Self::GrownMegabytes => ("Memory has grown by", "MB"),
            Self::GrownPercent => ("Memory has grown by", "%"),
            Self::PassedMegabytes => ("Memory has passed", "MB"),
            Self::Minutes => ("Every", "minutes"),
            Self::Most => ("Take no more than", "snapshots"),
        }
    }

    /// Returns the number that `text` gives.
    ///
    /// # Errors
    ///
    /// Returns that it is none that makes sense.
    pub(crate) fn parse(self, text: &str) -> Result<u32, String> {
        let number = text.trim().parse::<u32>().ok().filter(|number| (1..=LARGEST_NUMBER).contains(number));
        number.ok_or_else(|| format!("{} must be a whole number from 1 to {LARGEST_NUMBER}.", self.name()))
    }
}

/// The numbers of a condition, in the order of [`ConditionKind::ALL`]. A snapshot is taken as soon as one of them says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConditionValues([Option<u32>; 5]);

impl ConditionValues {
    /// Creates the condition with `numbers`, in the order of [`ConditionKind::ALL`].
    ///
    /// # Errors
    ///
    /// Returns that none of them says when a snapshot is taken.
    pub(crate) fn new(numbers: [Option<u32>; 5]) -> Result<Self, String> {
        let [grown, percent, passed, minutes, _] = numbers;
        if [grown, percent, passed, minutes].iter().all(Option::is_none) {
            return Err("At least one condition has to say when a snapshot is taken.".to_owned());
        }
        Ok(Self(numbers))
    }

    /// Returns the condition that `arguments` give, or `None` when they give no number at all.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with them.
    pub(crate) fn from_arguments(arguments: &CommandArguments) -> Result<Option<Self>, String> {
        let mut numbers = [None; 5];
        for (number, kind) in numbers.iter_mut().zip(ConditionKind::ALL) {
            *number = arguments.get(kind.name()).map(|text| kind.parse(text)).transpose()?;
        }
        if numbers.iter().all(Option::is_none) { Ok(None) } else { Self::new(numbers).map(Some) }
    }

    /// Returns the condition as state: each number that it has, by its name.
    pub(crate) fn state(self) -> Map<String, Value> {
        ConditionKind::ALL.into_iter().zip(self.0).map(|(kind, number)| (kind.name().to_owned(), number.into())).collect()
    }
}

/// A condition that is being looked at while the program runs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ActiveCondition {
    /// Its numbers.
    values: ConditionValues,
    /// The memory from which growth is counted: that at the last snapshot, or at the start of the condition.
    base: u64,
    /// The time from which minutes are counted.
    since: SessionTime,
    /// When the last snapshot was taken, whoever took it.
    last_snapshot: Option<SessionTime>,
    /// Whether the memory was above the limit when it was looked at last.
    was_above: bool,
    /// Whether it has passed the limit since the last snapshot.
    has_passed: bool,
    /// How many snapshots the condition has taken.
    taken: u32,
}

impl ActiveCondition {
    /// Starts the condition `values` at `now` with `bytes` of memory. The last snapshot before that was taken at `last_snapshot`.
    pub(crate) fn start(values: ConditionValues, now: SessionTime, bytes: u64, last_snapshot: Option<SessionTime>) -> Self {
        let mut condition = Self { values, base: bytes, since: now, last_snapshot, was_above: false, has_passed: false, taken: 0 };
        condition.was_above = condition.is_above(bytes);
        condition
    }

    /// Returns whether `bytes` are above the limit, if there is one.
    fn is_above(&self, bytes: u64) -> bool {
        let ConditionValues([_, _, limit, _, _]) = self.values;
        limit.is_some_and(|megabytes| bytes > u64::from(megabytes).saturating_mul(MEGABYTE))
    }

    /// Looks at the memory, which has `bytes` at `now`, and returns whether a snapshot is due.
    pub(crate) fn look(&mut self, now: SessionTime, bytes: u64) -> bool {
        let is_above = self.is_above(bytes);
        self.has_passed |= is_above && !self.was_above;
        self.was_above = is_above;
        let after = |time: SessionTime| now.milliseconds() - time.milliseconds();
        if self.last_snapshot.is_some_and(|last| after(last) < SHORTEST_PAUSE) {
            return false;
        }
        let ConditionValues([grown, percent, _, minutes, _]) = self.values;
        let growth = bytes.saturating_sub(self.base);
        let has_grown = grown.is_some_and(|megabytes| growth >= u64::from(megabytes).saturating_mul(MEGABYTE));
        let is_larger = percent.is_some_and(|share| growth > 0 && u128::from(growth) * 100 >= u128::from(self.base) * u128::from(share));
        let is_time = minutes.is_some_and(|count| after(self.since) >= f64::from(count) * 60_000.0);
        has_grown || is_larger || is_time || self.has_passed
    }

    /// Takes note that somebody took a snapshot at `now`, when the memory had `bytes`.
    pub(crate) const fn note_snapshot(&mut self, now: SessionTime, bytes: u64) {
        (self.base, self.since, self.last_snapshot, self.has_passed) = (bytes, now, Some(now), false);
    }

    /// Counts a snapshot that the condition has taken, and returns whether that was the last one it may take.
    pub(crate) fn count(&mut self) -> bool {
        self.taken = self.taken.saturating_add(1);
        let ConditionValues([_, _, _, _, most]) = self.values;
        most.is_some_and(|limit| self.taken >= limit)
    }

    /// Returns the condition as state: its numbers and how many snapshots it has taken.
    pub(crate) fn state(&self) -> Value {
        let mut fields = self.values.state();
        fields.insert("taken".to_owned(), self.taken.into());
        Value::Object(fields)
    }
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_condition.rs"]
mod tests;
