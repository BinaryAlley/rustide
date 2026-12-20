//! The [`Budget`] type and the reader of `perf/budgets.toml`.

use std::{collections::HashSet, fmt};

use anyhow::{Context, anyhow, bail};

/// A unit in which a performance budget and its measurement are stated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BudgetUnit {
    /// Milliseconds.
    Milliseconds,
    /// Seconds.
    Seconds,
    /// Frames, as a count of frames that took too long.
    Frames,
    /// Megabytes.
    Megabytes,
}

impl BudgetUnit {
    /// Returns the unit named `name` in `perf/budgets.toml`, or an error naming the allowed units.
    fn from_name(name: &str) -> anyhow::Result<Self> {
        match name {
            "ms" => Ok(Self::Milliseconds),
            "seconds" => Ok(Self::Seconds),
            "frames" => Ok(Self::Frames),
            "MB" => Ok(Self::Megabytes),
            unknown => bail!("unknown unit `{unknown}`; the units are: ms, seconds, frames, MB"),
        }
    }
}

impl fmt::Display for BudgetUnit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Milliseconds => "ms",
            Self::Seconds => "seconds",
            Self::Frames => "frames",
            Self::Megabytes => "MB",
        })
    }
}

/// A platform on which a budget applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Platform {
    /// Windows.
    Windows,
    /// Linux.
    Linux,
    /// macOS.
    MacOs,
}

impl Platform {
    /// Returns the platform this program is running on.
    pub(crate) const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    /// Returns the platform named `name` in `perf/budgets.toml`, or an error naming the allowed platforms.
    fn from_name(name: &str) -> anyhow::Result<Self> {
        match name {
            "windows" => Ok(Self::Windows),
            "linux" => Ok(Self::Linux),
            "macos" => Ok(Self::MacOs),
            unknown => bail!("unknown platform `{unknown}`; the platforms are: windows, linux, macos"),
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::MacOs => "macos",
        })
    }
}

/// Whether a budget is measured by `cargo xtask perf` today or recorded without a measurement yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BudgetStatus {
    /// The measurement harness reports a value that is compared with the target.
    Measured,
    /// No measurement exists yet; the budget says why and is never reported as passed.
    NotMeasured,
}

impl fmt::Display for BudgetStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Measured => "measured",
            Self::NotMeasured => "not_measured",
        })
    }
}

/// One performance budget from `perf/budgets.toml`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Budget {
    /// The stable identifier the report prints.
    id: String,
    /// What is measured, in one sentence.
    description: String,
    /// The spec requirement or rule that sets the target.
    source: String,
    /// The key the measurement harness reports the value under.
    measurement: String,
    /// The limit the measured value must not exceed, or `None` for a budget with no recorded target yet.
    target: Option<f64>,
    /// The unit of the target and of the measured value.
    unit: BudgetUnit,
    /// The platforms the budget applies to.
    platforms: Vec<Platform>,
    /// Whether the budget is measured today.
    status: BudgetStatus,
    /// Why a budget is not measured yet.
    reason: Option<String>,
}

impl Budget {
    /// Returns the stable identifier of the budget.
    pub(crate) fn id(&self) -> &str {
        &self.id
    }

    /// Returns the key the measurement harness reports the value under.
    pub(crate) fn measurement(&self) -> &str {
        &self.measurement
    }

    /// Returns the limit the measured value must not exceed.
    pub(crate) fn target(&self) -> Option<f64> {
        self.target
    }

    /// Returns the unit of the target and of the measured value.
    pub(crate) fn unit(&self) -> BudgetUnit {
        self.unit
    }

    /// Returns whether the budget is measured today.
    pub(crate) fn status(&self) -> BudgetStatus {
        self.status
    }

    /// Returns why the budget is not measured yet.
    pub(crate) fn reason(&self) -> Option<&str> {
        self.reason.as_deref()
    }

    /// Returns whether the budget applies on `platform`.
    pub(crate) fn applies_to(&self, platform: Platform) -> bool {
        self.platforms.contains(&platform)
    }
}

/// Reads and checks every budget in `text`, the content of `perf/budgets.toml`.
///
/// # Errors
///
/// Returns an error when `text` is not valid TOML in the budget format, or when a budget is missing a value, has a value outside its allowed choices, or
/// repeats an identifier or measurement.
pub(crate) fn parse_budgets(text: &str) -> anyhow::Result<Vec<Budget>> {
    let file: BudgetFile = toml::from_str(text).context("reading perf/budgets.toml")?;
    if file.budget.is_empty() {
        bail!("perf/budgets.toml defines no budgets");
    }
    let mut ids = HashSet::new();
    let mut measurements = HashSet::new();
    let mut budgets = Vec::with_capacity(file.budget.len());
    for raw in file.budget {
        let budget = check_budget(raw)?;
        if !ids.insert(budget.id.clone()) {
            bail!("budget `{}`: the id is used twice", budget.id);
        }
        if !measurements.insert(budget.measurement.clone()) {
            bail!("budget `{}`: the measurement `{}` is used twice", budget.id, budget.measurement);
        }
        budgets.push(budget);
    }
    Ok(budgets)
}

/// The content of `perf/budgets.toml` as serde reads it, before the values are checked.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BudgetFile {
    /// The `[[budget]]` entries, in file order.
    budget: Vec<RawBudget>,
}

/// One `[[budget]]` entry before its values are checked.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBudget {
    /// The identifier.
    id: String,
    /// What is measured.
    description: String,
    /// The spec requirement or rule.
    source: String,
    /// The measurement key.
    measurement: String,
    /// The limit, if the budget records one.
    target: Option<f64>,
    /// The unit name.
    unit: String,
    /// The platform names.
    platforms: Vec<String>,
    /// The status name.
    status: String,
    /// Why the budget is not measured.
    reason: Option<String>,
}

/// Checks one entry and returns the budget it describes, or an error naming the fault and the budget's id.
fn check_budget(raw: RawBudget) -> anyhow::Result<Budget> {
    let id = check_name(&raw.id, "id")?;
    let description = check_text(&id, "description", &raw.description)?;
    let source = check_text(&id, "source", &raw.source)?;
    let measurement = check_name(&raw.measurement, "measurement")?;
    let unit = BudgetUnit::from_name(&raw.unit).map_err(|error| anyhow!("budget `{id}`: {error}"))?;
    let platforms = check_platforms(&id, &raw.platforms)?;
    let status = match raw.status.as_str() {
        "measured" => BudgetStatus::Measured,
        "not_measured" => BudgetStatus::NotMeasured,
        unknown => bail!("budget `{id}`: unknown status `{unknown}`; the statuses are: measured, not_measured"),
    };
    if let Some(target) = raw.target
        && !(target.is_finite() && target >= 0.0)
    {
        bail!("budget `{id}`: the target must be a non-negative finite number, not {target}");
    }
    let reason = check_reason(&id, status, raw.target, raw.reason)?;
    Ok(Budget { id, description, source, measurement, target: raw.target, unit, platforms, status, reason })
}

/// Returns `text` trimmed, or an error naming the budget and the field when it is blank.
fn check_text(id: &str, field: &str, text: &str) -> anyhow::Result<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        bail!("budget `{id}`: the {field} must not be blank");
    }
    Ok(trimmed.to_owned())
}

/// Returns `text` trimmed, or an error when it is blank or holds white space.
fn check_name(text: &str, field: &str) -> anyhow::Result<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        bail!("budget: the {field} must not be blank");
    }
    if trimmed.chars().any(char::is_whitespace) {
        bail!("budget `{trimmed}`: the {field} must not contain white space");
    }
    Ok(trimmed.to_owned())
}

/// Returns the platforms named in `names`, or an error when there are none, one is unknown, or one repeats.
fn check_platforms(id: &str, names: &[String]) -> anyhow::Result<Vec<Platform>> {
    if names.is_empty() {
        bail!("budget `{id}`: platforms must list at least one platform");
    }
    let mut platforms: Vec<Platform> = Vec::with_capacity(names.len());
    for name in names {
        let platform = Platform::from_name(name).map_err(|error| anyhow!("budget `{id}`: {error}"))?;
        if platforms.contains(&platform) {
            bail!("budget `{id}`: the platform `{platform}` is listed twice");
        }
        platforms.push(platform);
    }
    Ok(platforms)
}

/// Checks the target and reason of a budget against its status and returns the reason it keeps.
fn check_reason(id: &str, status: BudgetStatus, target: Option<f64>, reason: Option<String>) -> anyhow::Result<Option<String>> {
    match status {
        BudgetStatus::Measured => {
            if target.is_none() {
                bail!("budget `{id}`: a measured budget needs a target");
            }
            if reason.is_some() {
                bail!("budget `{id}`: only a budget that is not measured may give a reason");
            }
            Ok(None)
        }
        BudgetStatus::NotMeasured => {
            let reason = reason.context(format!("budget `{id}`: a budget that is not measured needs a reason"))?;
            let reason = check_text(id, "reason", &reason)?;
            Ok(Some(reason))
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/budget.rs"]
mod tests;
