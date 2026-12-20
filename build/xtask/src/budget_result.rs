//! Comparing measured performance values with the budgets and reporting the outcome.

use std::collections::BTreeMap;

use anyhow::{Context, bail};

use crate::budget::{Budget, BudgetStatus, BudgetUnit, Platform};

/// What the measurement harnesses reported: a value for each measurement they took, and a reason for each measurement they could not take on this platform.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct MeasurementResults {
    /// The measured values, by the key the harness reported them under.
    values: BTreeMap<String, f64>,
    /// The measurements the harness could not take, by key, with the reason it gave.
    not_measured: BTreeMap<String, String>,
}

impl MeasurementResults {
    /// Returns an empty set of results.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Records `value` for the measurement `measurement`.
    ///
    /// # Errors
    ///
    /// Returns an error when the measurement already has a value or a reason.
    pub(crate) fn insert_value(&mut self, measurement: &str, value: f64) -> anyhow::Result<()> {
        if self.values.contains_key(measurement) || self.not_measured.contains_key(measurement) {
            bail!("the measurement `{measurement}` was reported more than once");
        }
        if measurement.trim().is_empty() {
            bail!("a measurement key must not be blank");
        }
        self.values.insert(measurement.to_owned(), value);
        Ok(())
    }

    /// Records that the measurement `measurement` could not be taken, and why.
    ///
    /// # Errors
    ///
    /// Returns an error when the measurement already has a value or a reason, or when `reason` is blank.
    pub(crate) fn insert_not_measured(&mut self, measurement: &str, reason: &str) -> anyhow::Result<()> {
        if measurement.trim().is_empty() {
            bail!("a measurement key must not be blank");
        }
        if reason.trim().is_empty() {
            bail!("the reason the measurement `{measurement}` was not taken must not be blank");
        }
        if self.values.contains_key(measurement) || self.not_measured.contains_key(measurement) {
            bail!("the measurement `{measurement}` was reported more than once");
        }
        self.not_measured.insert(measurement.to_owned(), reason.trim().to_owned());
        Ok(())
    }

    /// Takes over every measurement of `other`.
    ///
    /// # Errors
    ///
    /// Returns an error and changes nothing when `other` repeats a measurement this set already holds.
    pub(crate) fn merge(&mut self, other: Self) -> anyhow::Result<()> {
        for (measurement, reason) in &other.not_measured {
            if self.values.contains_key(measurement) || self.not_measured.contains_key(measurement) {
                bail!("the measurement `{measurement}` was reported more than once");
            }
            if reason.trim().is_empty() {
                bail!("the reason the measurement `{measurement}` was not taken must not be blank");
            }
        }
        for measurement in other.values.keys() {
            if self.values.contains_key(measurement) || self.not_measured.contains_key(measurement) {
                bail!("the measurement `{measurement}` was reported more than once");
            }
            if measurement.trim().is_empty() {
                bail!("a measurement key must not be blank");
            }
        }
        self.values.extend(other.values);
        self.not_measured.extend(other.not_measured);
        Ok(())
    }
}

/// What one budget came to on the platform the check runs on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum BudgetOutcome {
    /// The measured value is within the target.
    Passed {
        /// The budget that was checked.
        budget: Budget,
        /// The measured value.
        measured: f64,
    },
    /// The measured value is above the target.
    Exceeded {
        /// The budget that was checked.
        budget: Budget,
        /// The measured value.
        measured: f64,
    },
    /// No value was measured, and the budget or harness says why. Never a pass (AGENTS.md rule 53).
    NotMeasured {
        /// The budget that was not checked.
        budget: Budget,
        /// Why there is no value.
        reason: String,
    },
    /// The budget does not apply on this platform.
    NotApplicable {
        /// The budget that does not apply.
        budget: Budget,
        /// The platform it was checked on.
        platform: Platform,
    },
    /// The budget is marked as measured, but the harness sent no usable value and no reason. A failure of the harness or the budget file.
    Missing {
        /// The budget that has no value.
        budget: Budget,
        /// What is wrong.
        reason: String,
    },
}

/// Compares each budget in `budgets` with `results` on `platform`, in the order of the budget file.
pub(crate) fn evaluate_budgets(budgets: &[Budget], results: &MeasurementResults, platform: Platform) -> Vec<BudgetOutcome> {
    budgets.iter().cloned().map(|budget| evaluate_budget(budget, results, platform)).collect()
}

/// Compares one budget with `results` on `platform`.
fn evaluate_budget(budget: Budget, results: &MeasurementResults, platform: Platform) -> BudgetOutcome {
    if !budget.applies_to(platform) {
        return BudgetOutcome::NotApplicable { budget, platform };
    }
    if budget.status() == BudgetStatus::NotMeasured {
        let reason = budget.reason().map_or_else(|| "the budget is not measured".to_owned(), str::to_owned);
        return BudgetOutcome::NotMeasured { budget, reason };
    }
    if let Some(reason) = results.not_measured.get(budget.measurement()) {
        return BudgetOutcome::NotMeasured { budget, reason: reason.clone() };
    }
    let Some(measured) = results.values.get(budget.measurement()).copied() else {
        let reason = format!("the measurement harness did not report `{}`", budget.measurement());
        return BudgetOutcome::Missing { budget, reason };
    };
    if !measured.is_finite() {
        let reason = format!("the measurement harness reported a non-finite value for `{}`", budget.measurement());
        return BudgetOutcome::Missing { budget, reason };
    }
    let Some(target) = budget.target() else {
        let reason = format!("the budget `{}` has no target", budget.id());
        return BudgetOutcome::Missing { budget, reason };
    };
    if measured <= target { BudgetOutcome::Passed { budget, measured } } else { BudgetOutcome::Exceeded { budget, measured } }
}

/// The report of one run of `cargo xtask perf`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BudgetReport {
    /// The text to print, one line for each budget and a summary line.
    pub(crate) text: String,
    /// How many measured budgets were exceeded or had no value the harness should have reported.
    pub(crate) failure_count: usize,
    /// How many applicable budgets were measured, whether they passed or not.
    pub(crate) measured_count: usize,
    /// How many budgets had no measurement.
    pub(crate) not_measured_count: usize,
    /// How many budgets do not apply on this platform.
    pub(crate) not_applicable_count: usize,
}

/// Formats the outcome of every budget as the table that `cargo xtask perf` prints.
pub(crate) fn format_report(outcomes: &[BudgetOutcome], platform: Platform) -> BudgetReport {
    let mut lines = vec![format!("performance budgets on {platform}:")];
    let (mut passed_count, mut exceeded_count, mut missing_count) = (0_usize, 0_usize, 0_usize);
    let (mut not_measured_count, mut not_applicable_count) = (0_usize, 0_usize);
    for outcome in outcomes {
        let line = match outcome {
            BudgetOutcome::Passed { budget, measured } => {
                passed_count = passed_count.saturating_add(1);
                format!("PASS  {}  target <= {}  measured {}", budget.id(), format_target(budget), format_amount(*measured, budget.unit()))
            }
            BudgetOutcome::Exceeded { budget, measured } => {
                exceeded_count = exceeded_count.saturating_add(1);
                format!("FAIL  {}  target <= {}  measured {}", budget.id(), format_target(budget), format_amount(*measured, budget.unit()))
            }
            BudgetOutcome::NotMeasured { budget, reason } => {
                not_measured_count = not_measured_count.saturating_add(1);
                format!("NOT MEASURED  {}  {reason}", budget.id())
            }
            BudgetOutcome::NotApplicable { budget, platform: other_platform } => {
                not_applicable_count = not_applicable_count.saturating_add(1);
                format!("NOT APPLICABLE  {}  (does not apply on {other_platform})", budget.id())
            }
            BudgetOutcome::Missing { budget, reason } => {
                missing_count = missing_count.saturating_add(1);
                format!("MISSING  {}  {reason}", budget.id())
            }
        };
        lines.push(line);
    }
    let failure_count = exceeded_count.saturating_add(missing_count);
    let measured_count = passed_count.saturating_add(exceeded_count);
    lines.push(format!(
        "passed {passed_count}, exceeded {exceeded_count}, missing {missing_count}, not measured {not_measured_count}, not applicable {not_applicable_count}"
    ));
    BudgetReport { text: lines.join("\n"), failure_count, measured_count, not_measured_count, not_applicable_count }
}

/// Returns the target of `budget` and its unit as the report prints it.
fn format_target(budget: &Budget) -> String {
    budget.target().map_or_else(|| "no target".to_owned(), |target| format_amount(target, budget.unit()))
}

/// Returns `value` with its unit, in the precision the report uses for `unit`.
fn format_amount(value: f64, unit: BudgetUnit) -> String {
    match unit {
        BudgetUnit::Milliseconds => format!("{value:.2} ms"),
        BudgetUnit::Seconds => format!("{value:.3} s"),
        BudgetUnit::Frames => format!("{value:.0} frames"),
        BudgetUnit::Megabytes => format!("{value:.2} MB"),
    }
}

/// Reads the JSON output of one measurement harness run, with the context of the mode that produced it.
///
/// # Errors
///
/// Returns an error when `json` is not a harness result or holds a repeated or blank measurement.
pub(crate) fn parse_harness_output(json: &[u8], mode: &str) -> anyhow::Result<MeasurementResults> {
    let output: HarnessOutput = serde_json::from_slice(json).with_context(|| format!("reading the output of the performance harness mode `{mode}`"))?;
    let mut results = MeasurementResults::new();
    for (measurement, value) in output.measurements {
        results.insert_value(&measurement, value).with_context(|| format!("harness mode `{mode}`"))?;
    }
    for (measurement, reason) in output.not_measured {
        results.insert_not_measured(&measurement, &reason).with_context(|| format!("harness mode `{mode}`"))?;
    }
    Ok(results)
}

/// The JSON object a measurement harness run prints on standard output.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct HarnessOutput {
    /// The measured values, by measurement key.
    measurements: BTreeMap<String, f64>,
    /// The measurements that could not be taken, by key, with the reason.
    #[serde(default)]
    not_measured: BTreeMap<String, String>,
}

#[cfg(test)]
#[path = "../tests/unit/budget_result.rs"]
mod tests;
