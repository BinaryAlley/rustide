//! The [`PackageDeprecation`] type.

/// What its author says about a version that should not be used any more (NUGET-013).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageDeprecation {
    /// Why, at most [`crate::PackageMessageLimits::WARNING_COUNT`]. A reason that the source does not name is left out.
    pub reasons: Vec<DeprecationReason>,
    /// The author's own words.
    pub message: Option<String>,
    /// What to use instead.
    pub alternative: Option<PackageAlternative>,
}

/// Why a version is deprecated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeprecationReason {
    /// Nobody works on it any more.
    Legacy,
    /// It has serious defects.
    CriticalBugs,
    /// Something else, which the message may say.
    Other,
}

/// The package to use instead of a deprecated one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PackageAlternative {
    /// The name of the package.
    pub name: String,
    /// The versions that are meant, such as `[2.0.0, )`, or `None` for any.
    pub version_range: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/package_deprecation.rs"]
mod tests;
